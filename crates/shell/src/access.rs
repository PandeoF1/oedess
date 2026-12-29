//! Screen readers and other assistive tools, through UI Automation.
//!
//! Costs nothing until such a tool asks for a window's content: only then is a tree built and kept up to date.

use std::cell::RefCell;
use std::collections::HashMap;

use accesskit::{
    Action, ActionData, ActionHandler, ActionRequest, ActivationHandler, Node as AkNode, NodeId, Rect, Role as AkRole, Toggled, TreeId,
    TreeInfo, TreeUpdate,
};
use accesskit_windows::Adapter;
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::UI::WindowsAndMessaging::PostMessageW;

use crate::ui::{Id, Node, Role};
use crate::window::WM_ACCESS;

const ROOT: NodeId = NodeId(0);

/// What an assistive tool asked for, sent through the message queue because it may come from another thread.
pub enum Request {
    Click(Id),
    Menu(Id),
    Focus(Id),
    Set(Id, f32),
    Step(Id, f32),
}

struct Handler(isize);

impl ActionHandler for Handler {
    fn do_action(&mut self, r: ActionRequest) {
        let id = r.target_node.0;
        let request = match (r.action, r.data) {
            (Action::Click, _) => Request::Click(id),
            (Action::ShowContextMenu, _) => Request::Menu(id),
            (Action::Focus, _) => Request::Focus(id),
            (Action::SetValue, Some(ActionData::NumericValue(v))) => Request::Set(id, v as f32),
            (Action::Increment, _) => Request::Step(id, 1.0),
            (Action::Decrement, _) => Request::Step(id, -1.0),
            _ => return,
        };
        let p = Box::into_raw(Box::new(request));
        unsafe {
            if PostMessageW(Some(HWND(self.0 as _)), WM_ACCESS, WPARAM(0), LPARAM(p as isize)).is_err() {
                drop(Box::from_raw(p));
            }
        }
    }
}

struct Entry {
    adapter: Adapter,
    content: Content,
}

#[derive(Default)]
struct Content {
    title: String,
    nodes: Vec<Node>,
    focus: Option<Id>,
    scale: f32,
}

struct Initial(Option<TreeUpdate>);

impl ActivationHandler for Initial {
    fn request_initial_tree(&mut self) -> Option<TreeUpdate> {
        self.0.take()
    }
}

impl Content {
    fn tree(&self) -> TreeUpdate {
        let mut root = AkNode::new(AkRole::Window);
        root.set_label(self.title.as_str());
        root.set_children(self.nodes.iter().map(|n| NodeId(n.id)).collect::<Vec<_>>());
        let mut nodes = vec![(ROOT, root)];
        nodes.extend(self.nodes.iter().map(|n| (NodeId(n.id), self.node(n))));
        let focus = self.focus.filter(|f| self.nodes.iter().any(|n| n.id == *f)).map_or(ROOT, NodeId);
        TreeUpdate { nodes, tree: Some(TreeInfo::new(ROOT)), tree_id: TreeId::ROOT, focus }
    }

    fn node(&self, n: &Node) -> AkNode {
        let mut a = AkNode::new(match n.role {
            Role::Button => AkRole::Button,
            Role::MenuItem => AkRole::MenuItem,
            Role::Toggle => AkRole::Switch,
            Role::Choice => AkRole::RadioButton,
            Role::Slider => AkRole::Slider,
            Role::Text => AkRole::Label,
            Role::Field => AkRole::SearchInput,
        });
        let r = n.rect.scale(self.scale);
        a.set_bounds(Rect { x0: r.x as f64, y0: r.y as f64, x1: r.right() as f64, y1: r.bottom() as f64 });
        if n.role == Role::Text {
            a.set_value(n.label.as_str());
            return a;
        }
        a.set_label(n.label.as_str());
        a.add_action(Action::Focus);
        if n.action.is_some() {
            a.add_action(Action::Click);
        }
        if n.alt.is_some() {
            a.add_action(Action::ShowContextMenu);
        }
        if let Some(c) = n.checked {
            a.set_toggled(if c { Toggled::True } else { Toggled::False });
        }
        if let Some((v, _)) = n.range {
            a.set_numeric_value(v.value as f64);
            a.set_min_numeric_value(v.min as f64);
            a.set_max_numeric_value(v.max as f64);
            for x in [Action::SetValue, Action::Increment, Action::Decrement] {
                a.add_action(x);
            }
        }
        a
    }
}

thread_local!(static WINDOWS: RefCell<HashMap<isize, Entry>> = RefCell::default());

pub fn attach(hwnd: HWND, title: &str) {
    let adapter = Adapter::new(accesskit_windows::HWND(hwnd.0), false, Handler(hwnd.0 as isize));
    let content = Content { title: title.into(), scale: 1.0, ..Default::default() };
    WINDOWS.with_borrow_mut(|w| w.insert(hwnd.0 as isize, Entry { adapter, content }));
}

pub fn detach(hwnd: HWND) {
    let e = WINDOWS.with_borrow_mut(|w| w.remove(&(hwnd.0 as isize)));
    drop(e);
}

pub fn update(hwnd: HWND, nodes: &[Node], focus: Option<Id>, scale: f32) {
    let events = WINDOWS.with_borrow_mut(|w| {
        let e = w.get_mut(&(hwnd.0 as isize))?;
        // Two of the same name would bring the whole program down.
        let mut seen = std::collections::HashSet::new();
        e.content.nodes = nodes.iter().filter(|n| seen.insert(n.id)).cloned().collect();
        e.content.focus = focus;
        e.content.scale = scale;
        let c = &e.content;
        e.adapter.update_if_active(|| c.tree())
    });
    // Raised outside of the borrow: listeners may call straight back into the window.
    if let Some(e) = events {
        e.raise();
    }
}

pub fn focus_changed(hwnd: HWND, focused: bool) {
    let events = WINDOWS.with_borrow_mut(|w| w.get_mut(&(hwnd.0 as isize))?.adapter.update_window_focus_state(focused));
    if let Some(e) = events {
        e.raise();
    }
}

/// Answers `WM_GETOBJECT`.
pub fn object(hwnd: HWND, wp: WPARAM, lp: LPARAM) -> Option<LRESULT> {
    let r = WINDOWS.with(|w| {
        let mut w = w.try_borrow_mut().ok()?;
        let e = w.get_mut(&(hwnd.0 as isize))?;
        let mut initial = Initial(Some(e.content.tree()));
        e.adapter.handle_wm_getobject(accesskit_windows::WPARAM(wp.0), accesskit_windows::LPARAM(lp.0), &mut initial)
    });
    r.map(|r| {
        let l: accesskit_windows::LRESULT = r.into();
        LRESULT(l.0)
    })
}
