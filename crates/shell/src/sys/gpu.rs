//! The graphics card: how busy, how hot, how full. The kernel keeps these figures for every card, whoever made it; they are the
//! ones the Task Manager shows.

use std::time::Instant;

use windows::Wdk::Graphics::Direct3D::*;
use windows::Win32::Foundation::LUID;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Card {
    /// 0..=1
    pub load: f32,
    /// Degrees Celsius. `None`: the driver does not say.
    pub heat: Option<f32>,
    /// Share of the power it is made for, 0..=1.
    pub power: Option<f32>,
    /// Turns per minute, 0 when the fan is at rest.
    pub fan: Option<u32>,
    pub used: u64,
    pub total: u64,
}

pub struct Gpu {
    luid: LUID,
    adapter: u32,
    /// Running time of each engine at the last look, in 100 ns units.
    engines: Vec<i64>,
    segments: u32,
    total: u64,
    at: Instant,
}

impl Gpu {
    /// `total`: its own memory, in bytes.
    pub fn open(luid: LUID, total: u64) -> Option<Self> {
        let mut o = D3DKMT_OPENADAPTERFROMLUID { AdapterLuid: luid, ..Default::default() };
        unsafe { D3DKMTOpenAdapterFromLuid(&mut o) }.is_ok().then_some(())?;
        let mut me = Self { luid, adapter: o.hAdapter, engines: Vec::new(), segments: 0, total, at: Instant::now() };
        let i = unsafe { me.ask(D3DKMT_QUERYSTATISTICS_ADAPTER, 0)?.AdapterInformation };
        me.engines = vec![0; i.NodeCount.min(64) as usize];
        me.segments = i.NbSegments.min(32);
        me.sample();
        Some(me)
    }

    fn ask(&self, what: D3DKMT_QUERYSTATISTICS_TYPE, index: u32) -> Option<D3DKMT_QUERYSTATISTICS_RESULT> {
        let mut q = D3DKMT_QUERYSTATISTICS { Type: what, AdapterLuid: self.luid, ..Default::default() };
        // Engines and segments are numbered in the same place.
        q.Anonymous.QueryNode.NodeId = index;
        // Declared read-only, but this is also where the answer goes.
        unsafe { D3DKMTQueryStatistics(&raw mut q) }.is_ok().then_some(q.QueryResult)
    }

    /// Load since the previous call: that of the busiest engine, as in the Task Manager.
    pub fn sample(&mut self) -> Card {
        let elapsed = (self.at.elapsed().as_nanos() as f32 / 100.0).max(1.0);
        self.at = Instant::now();
        let mut load = 0.0f32;
        for i in 0..self.engines.len() {
            let Some(r) = self.ask(D3DKMT_QUERYSTATISTICS_NODE, i as u32) else { continue };
            let now = unsafe { r.NodeInformation.GlobalInformation.RunningTime };
            load = load.max((now - self.engines[i]) as f32 / elapsed);
            self.engines[i] = now;
        }
        let mut used = 0;
        for i in 0..self.segments {
            let Some(r) = self.ask(D3DKMT_QUERYSTATISTICS_SEGMENT, i) else { continue };
            let s = unsafe { r.SegmentInformation };
            // The others are windows on the memory of the computer.
            if s.Aperture == 0 {
                used += s.BytesResident;
            }
        }
        let mut p = D3DKMT_ADAPTER_PERFDATA::default();
        let mut q = D3DKMT_QUERYADAPTERINFO {
            hAdapter: self.adapter,
            Type: KMTQAITYPE_ADAPTERPERFDATA,
            pPrivateDriverData: (&raw mut p).cast(),
            PrivateDriverDataSize: size_of::<D3DKMT_ADAPTER_PERFDATA>() as u32,
        };
        let known = unsafe { D3DKMTQueryAdapterInfo(&mut q) }.is_ok();
        // Tenths, both of them. A card that knows nothing says zero.
        let heat = (known && p.Temperature > 0).then_some(p.Temperature as f32 / 10.0);
        let power = (known && p.Power > 0).then_some(p.Power as f32 / 1000.0);
        let fan = heat.is_some().then_some(p.FanRPM);
        Card { load: load.clamp(0.0, 1.0), heat, power, fan, used, total: self.total }
    }
}

impl Drop for Gpu {
    fn drop(&mut self) {
        let _ = unsafe { D3DKMTCloseAdapter(&D3DKMT_CLOSEADAPTER { hAdapter: self.adapter }) };
    }
}
