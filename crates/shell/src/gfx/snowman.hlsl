
// Somebody made of snow, and what it wears. Read after snow.hlsl.
//
// aux and p: the bank under its feet, as for a ball. c0: its foot on the screen, how far it leans, its age. c1: the radii of its
// balls, the last one 0 when there are only two, and how much it has just been hurt. q: which way it looks, right and up, and how
// far above its head the hat still is, below 0 without one. Alone, a hat has its middle in c0, the radius of the head it has left
// in c1.x, and how far it has turned in c0.z.

static const float SNOW = 0, COAL = 1, CARROT = 2, WOOD = 3, FELT = 4, RIBBON = 5, WOOL = 6;

struct Body
{
    float3 low, mid, head;  // middles, upright, from the foot
    float3 r;
    float2 lean;            // sine and cosine
    float3x3 face;          // from the world to the face
    float3x3 cap;           // the same for the hat
    float age, hurt, lift, wave, close;
    float neck;
    bool three;
};

float2 rotate(float2 p, float2 sc) { return float2(sc.y * p.x - sc.x * p.y, sc.x * p.x + sc.y * p.y); }

float melt(float a, float b, float k)
{
    float h = saturate(0.5 + 0.5 * (b - a) / k);
    return lerp(b, a, h) - k * h * (1 - h);
}

float rod(float3 p, float3 a, float3 b, float r1, float r2)
{
    float3 pa = p - a, ba = b - a;
    float h = saturate(dot(pa, ba) / dot(ba, ba));
    return length(pa - ba * h) - lerp(r1, r2, h);
}

float drum(float3 p, float r, float h, float soft)
{
    float2 d = float2(length(p.xz) - r, abs(p.y) - h) + soft;
    return min(max(d.x, d.y), 0) + length(max(d, 0)) - soft;
}

float2 nearer(float2 a, float d, float what) { return d < a.x ? float2(d, what) : a; }

float grown(float age, float from, float over)
{
    float t = saturate((age - from) / over) - 1;
    return max(1 + 2.4 * t * t * t + 1.4 * t * t, 0.001);
}

// A top hat that has seen a few winters. `p` from the middle of its brim, in radii of the head.
float2 hat(float3 p)
{
    // The brim curls up at the sides.
    float3 q = p;
    q.y -= 0.10 * q.x * q.x - 0.04 * q.z * q.z;
    float2 o = float2(drum(q, 0.98, 0.035, 0.03), FELT);
    float up = p.y;
    float wide = 0.62 + 0.05 * saturate(up) + 0.012 * sin(up * 9 + p.x * 3);
    float crown = drum(p - float3(0, 0.50, 0), wide, 0.50, 0.06);
    o = nearer(o, crown, FELT);
    o = nearer(o, drum(p - float3(0, 0.17, 0), wide + 0.018, 0.125, 0.02), RIBBON);
    // It has snowed on it: a cushion on top, and what the brim could hold, more on the side of the wind.
    float puffy = 0.05 * (bumps(p * 4.3 + 4) - 0.5) + 0.025 * (bumps(p * 11) - 0.5);
    float3 c = (p - float3(-0.02, 0.98, 0)) / float3(wide * 0.97, 0.20, wide * 0.97);
    o = nearer(o, (length(c) - 1) * 0.20 * 0.9 - puffy, SNOW);
    float rest = 0.045 + 0.075 * saturate(bumps(float3(p.xz * 1.6 + 7, 2)) * 1.5 - 0.35);
    o = nearer(o, length(float2(length(p.xz) - 0.79, (q.y - 0.035) * 1.25)) - rest - puffy * 0.6, SNOW);
    return o;
}

float2 solid(Body b, float3 p, float unit)
{
    float3 u = p;
    u.xy = rotate(u.xy, b.lean);
    float R = b.r.x;
    float3 g = u / unit;
    // The three balls, pressed together where they meet.
    float skin = 1.7 * unit * (0.5 - bumps(g * 0.085)) + 1.1 * unit * (0.5 - bumps(g * 0.21)) + 0.6 * unit * (0.5 - bumps(g * 0.52));
    float d = length(u - b.low) - b.r.x;
    if (b.three)
        d = melt(d, length(u - b.mid) - b.r.y, 0.10 * b.r.y);
    float3 h = u - b.head;
    float rh = b.r.z;
    d = melt(d, length(h) - rh, 0.09 * rh);
    float2 o = float2(d + skin, SNOW);

    float3 chest = b.three ? b.mid : b.low;
    float rc = b.three ? b.r.y : b.r.x;
    float3 c = u - chest;

    // Buttons.
    float grow = grown(b.age, 0.30, 0.3);
    [loop] for (int i = 0; i < 3; i++)
    {
        float y = (0.44 - 0.36 * i) * rc;
        float3 at = float3(0.01 * rc * (i - 1), y, sqrt(max(rc * rc - y * y, 0)) * 0.99);
        o = nearer(o, length(c - at) - rc * grow * (0.085 + 0.030 * (bumps((c + i * 9) / rc * 9) - 0.5)), COAL);
    }

    // Arms: a branch, an elbow, and three fingers.
    grow = grown(b.age, 0.15, 0.35);
    float side = c.x < 0 ? -1 : 1;
    float lift = side > 0 ? b.wave : 0.10 * sin(b.age * 1.3);
    float3 a = float3(c.x * side, c.y, c.z);
    if (a.x > rc * 0.4)
    {
        float2 sc;
        sincos(0.38 + lift * 0.5, sc.x, sc.y);
        float3 shoulder = float3(0.80, 0.34, 0.18) * rc;
        float3 elbow = shoulder + float3(sc.y, sc.x * 0.9, 0.10) * rc * 0.62 * grow;
        sincos(0.62 + lift + 0.10 * side, sc.x, sc.y);
        float3 hand = elbow + float3(sc.y, sc.x, 0.12) * rc * 0.62 * grow;
        float bark = (bumps(a / rc * float3(9, 9, 9)) - 0.5) * 0.030 * rc;
        float w = 0.050 * rc;
        float arm = min(rod(a, shoulder, elbow, w * 1.25, w), rod(a, elbow, hand, w, w * 0.72));
        float3 dir = normalize(hand - elbow), over = float3(-dir.y, dir.x, 0);
        float long_ = 0.27 * rc * grow;
        arm = min(arm, rod(a, hand, hand + (dir * 0.95 + over * 0.10) * long_, w * 0.68, w * 0.34));
        arm = min(arm, rod(a, hand - dir * 0.05 * rc, hand + (dir * 0.45 + over * 0.80 + float3(0, 0, 0.2)) * long_, w * 0.60, w * 0.30));
        arm = min(arm, rod(a, hand - dir * 0.12 * rc, hand + (dir * 0.45 - over * 0.72) * long_ * 0.9, w * 0.60, w * 0.30));
        arm = min(arm, rod(a, lerp(shoulder, elbow, 0.62), lerp(shoulder, elbow, 0.62) + float3(0.10, 0.24, 0.05) * rc * grow, w * 0.6, w * 0.25));
        o = nearer(o, arm + bark, WOOD);
    }

    // The scarf: around the neck, and one end that swings.
    grow = grown(b.age, 0.62, 0.35);
    float3 n = u - float3(0, b.neck, b.head.z);
    float turn = atan2(n.x, n.z);
    float2 ring = float2(length(n.xz) - rh * (0.74 + 0.03 * sin(turn * 3)), n.y - 0.05 * rh * sin(turn * 2 + 1));
    ring.y *= 0.88;
    float knit = 0.012 * rh * sin(turn * 46) * sin(atan2(ring.y, ring.x) * 7);
    float scarf = length(ring) - rh * 0.225 * grow - knit;
    float3 knot = n - float3(0.36, -0.10, 0.80) * rh;
    scarf = min(scarf, length(knot * float3(1, 1.1, 1)) - rh * 0.23 * grow - 0.010 * rh * sin(knot.x / rh * 40) * sin(knot.y / rh * 40));
    float swing = -b.lean.x * 1.3 + 0.07 * sin(b.age * 1.7);
    float3 t = knot;
    float fallen = saturate(-t.y / (1.35 * rh * grow));
    t.x -= swing * rh * fallen * fallen + 0.10 * rh * fallen;
    // It lies on the belly.
    float3 on = u - chest;
    float lie = sqrt(max(rc * rc - on.y * on.y - on.x * on.x, 0)) + 0.05 * rh - on.z;
    t.z = lerp(t.z, -lie, saturate(fallen * 2.2) * step(0, rc - length(on.xy)));
    float3 half_ = float3(0.21 + 0.05 * fallen, 0.62 * grow, 0.055) * rh;
    float3 q = abs(t + float3(0, 0.70 * rh * grow, 0)) - half_;
    float weave = 0.011 * rh * sin(t.x / rh * 48) * sin(t.y / rh * 48);
    // Threads at its end.
    float fringe = fallen > 0.90 ? 0.030 * rh * saturate(sin(t.x / rh * 60)) * 1.5 : 0;
    scarf = min(scarf, length(max(q + fringe, 0)) + min(max(q.x, max(q.y, q.z)), 0) - 0.03 * rh - weave);
    o = nearer(o, scarf * 0.9, WOOL);

    // The face.
    float3 f = mul(b.face, h);
    grow = grown(b.age, 0.42, 0.3);
    float3 m = float3(abs(f.x), f.y, f.z);
    if (f.z > 0)
    {
        float3 eye = float3(0.36, 0.24, 0.885) * rh;
        float lump = rh * 0.03 * (bumps(f / rh * 8) - 0.5);
        float round = length((m - eye) * float3(1, b.close, 1)) - rh * 0.135 * grow + lump;
        float3 e = m - eye;
        float shut = min(rod(e, float3(-0.13, 0, 0.02) * rh, float3(0.10, 0.10, 0) * rh, 0.04 * rh, 0.035 * rh),
            rod(e, float3(-0.13, 0, 0.02) * rh, float3(0.10, -0.10, 0) * rh, 0.04 * rh, 0.035 * rh));
        o = nearer(o, b.hurt > 0.05 ? shut : round * 0.8, COAL);
        if (b.hurt > 0.05)
            o = nearer(o, length(f - float3(0, -0.46, 0.86) * rh) - 0.13 * rh, COAL);
        else
        {
            [loop] for (int k = 0; k < 3; k++)
            {
                float a = 0.17 + 0.34 * k;
                float3 s = float3(sin(a) * 0.56, 0.06 - cos(a) * 0.52, 0) * rh;
                s.z = sqrt(max(rh * rh - s.x * s.x - s.y * s.y, 0)) * 0.985;
                o = nearer(o, length(m - s) - rh * grow * (0.066 + 0.03 * (bumps(f / rh * 11 + k) - 0.5)), COAL);
            }
        }
        // A carrot, a little crooked, with the rings that it has.
        float3 z = f - float3(0, -0.02, 0.90) * rh;
        float along = saturate(z.z / (0.98 * rh * max(grown(b.age, 0.52, 0.35), 0.05)));
        z.y -= 0.10 * rh * along * along;
        z.x -= 0.03 * rh * sin(along * 5);
        float ringed = 0.010 * rh * (sin(along * 34 + bumps(f / rh * 6) * 5) * 0.5 + 0.5);
        float nose = rod(z, 0, float3(0, 0, 0.98 * rh * grown(b.age, 0.52, 0.35)), 0.155 * rh, 0.022 * rh) - ringed;
        o = nearer(o, nose * 0.85, CARROT);
    }

    if (b.lift >= 0)
    {
        float3 k = mul(b.cap, h) / rh - float3(0, 0.80 + b.lift, -0.04);
        float2 w = hat(k);
        o = nearer(o, w.x * rh * 0.85, w.y);
    }
    return o;
}

float2 scene(Body b, bool alone, float2x2 spin, float3 p, float unit)
{
    if (!alone)
        return solid(b, p, unit);
    p.xy = mul(spin, p.xy);
    float2 w = hat(p / b.r.z + float3(0, 0.45, 0));
    return float2(w.x * b.r.z * 0.85, w.y);
}

float4 man(Varying i)
{
    bool alone = i.q.w == HAT, shade_only = i.q.w == SHADE;
    float unit = i.p.w;
    Body b;
    b.three = i.c1.z > 0;
    b.r = b.three ? i.c1.xyz : i.c1.xxy;
    b.low = float3(0, 0.94 * i.c1.x, 0);
    b.mid = b.low + float3(0, (i.c1.x + i.c1.y) * 0.80, 0);
    b.head = b.three ? b.mid + float3(0, (i.c1.y + i.c1.z) * 0.80, 0) : b.mid;
    if (!b.three)
        b.mid = b.low;
    sincos(i.c0.z, b.lean.x, b.lean.y);
    b.age = i.c0.w;
    b.hurt = i.c1.w;
    b.lift = i.q.z;
    b.neck = b.head.y - 0.80 * b.r.z;
    float blink = frac((b.age + i.c1.x) / 4.3) * 4.3;
    b.close = 1 + 7 * smoothstep(0.12, 0.05, abs(blink - 0.1));
    float waves = frac(b.age / 11) * 11;
    float busy = waves < 1.8 ? sin(waves / 1.8 * 3.1416) : 0;
    b.wave = busy * (0.75 + 0.42 * sin(b.age * 11)) + 0.05 * sin(b.age * 1.1);
    float2 y, x;
    sincos(i.q.x, y.x, y.y);
    sincos(i.q.y, x.x, x.y);
    // First to the side, then up.
    float3x3 yaw = { y.y, 0, -y.x, 0, 1, 0, y.x, 0, y.y };
    float3x3 pitch = { 1, 0, 0, 0, x.y, -x.x, 0, x.x, x.y };
    b.face = mul(pitch, yaw);
    sincos(i.q.x * 0.5, y.x, y.y);
    sincos(-0.13, x.x, x.y);
    float3x3 half_yaw = { y.y, 0, -y.x, 0, 1, 0, y.x, 0, y.y };
    float3x3 tip = { x.y, -x.x, 0, x.x, x.y, 0, 0, 0, 1 };
    b.cap = mul(tip, half_yaw);
    float2x2 spin = { b.lean.y, -b.lean.x, b.lean.x, b.lean.y };

    float3 up = float3(0, VIEW.y, -VIEW.x);
    float2 off = (i.px - i.c0.xy) * float2(1, -1);
    float3 from = float3(off.x, 0, 0) + up * off.y;
    float tall = alone ? b.r.z : (b.head.y + b.r.z * 2.4);
    float2 span = alone ? float2(-1, 1) * b.r.z * 1.6 : float2(-(b.r.x + 0.5 * tall), b.r.x * 1.3 + 0.5 * tall);
    float t = span.y, close = 1000, passed = 0;
    float2 hit = 1000, best = 1000;
    bool found = false;
    [loop] for (int k = 0; k < 72 && !shade_only; k++)
    {
        hit = scene(b, alone, spin, from + EYE * t, unit);
        if (hit.x < close)
        {
            close = hit.x;
            best = hit;
            passed = t;
        }
        if (hit.x < 0.12)
        {
            found = true;
            break;
        }
        t -= hit.x * 0.86;
        if (t < span.x)
            break;
    }
    // A pixel that it only grazes gets a part of what it grazes.
    float cover = shade_only ? 0 : found ? 1 : saturate(1 - close / 0.9) * 0.9;
    t = passed;
    hit = best;
    float3 p = from + EYE * t;

    // On the snow.
    float3 ground = 0;
    bool lies = false;
    if (!alone && i.aux.w > 0)
    {
        Bank g;
        g.tile = i.aux;
        g.left = i.p.x; g.edge = i.p.y; g.column = i.p.z; g.unit = unit;
        g.ground = i.aux.w > 16;
        if (min(i.px.x - g.left, g.left + g.tile.z * g.column - i.px.x) > 0)
        {
            float middle = g.ground ? 0 : -0.5 * reach(g, i.c0.x);
            float3 foot = place(i.c0.xy, g.edge, middle);
            Found f = look(g, i.px);
            if (f.near > -5000)
            {
                float ahead = (foot.z + p.z) - f.near;
                cover *= smoothstep(-1.5 * unit, 1.5 * unit, ahead + (bumps(f.at / unit * 0.5) - 0.5) * 3 * unit);
                ground = f.at - foot;
                lies = true;
            }
        }
    }
    if (shade_only ? !lies : cover <= 0.002)
        return 0;

    // Its slope, how much of the sky it sees, and whether the sun reaches it, or the snow at its feet. One after the other in the same
    // loop: every place that asks for `scene` makes this a second longer to compile.
    float3 n = 0;
    float open = 1, weight = 0.34;
    float sun = 1, go = (shade_only ? 2 : 1.6) * unit, wide = shade_only ? 0.11 : 0.07;
    [loop] for (int v = shade_only ? 8 : 0; v < 28; v++)
    {
        if (v == 4)
            n = normalize(n);
        float3 e = float3(v == 0 || v == 3 ? 1 : -1, v >= 2 ? 1 : -1, v == 1 || v == 3 ? 1 : -1);
        float away = (v - 3) * (v - 3) * 0.045 * b.r.z + unit;
        float3 lit = (shade_only ? ground : p + n * unit) + SUN * go;
        float h = scene(b, alone, spin, v < 4 ? p + e * max(unit * 0.55, 0.6) : v < 8 ? p + n * away : lit, unit).x;
        if (v < 4)
            n += e * h;
        else if (v < 8)
        {
            open -= max(away - h, 0) / away * weight;
            weight *= 0.62;
        }
        else
        {
            sun = min(sun, 0.5 + 0.5 * h / (wide * go + 0.6 * unit));
            go += clamp(h, 1.5 * unit, 0.4 * b.r.x);
            if (sun <= 0 || go > tall * 1.5)
                break;
        }
    }
    sun = smoothstep(0, 1, saturate(sun));
    if (shade_only)
    {
        float r = b.r.x;
        float3 to = b.low - ground;
        float far = length(to);
        float dark = saturate(to.y / far) * r * r / (far * far) * 0.85 * smoothstep(2.4 * r, 1.2 * r, far);
        return SHADOW * saturate(max((1 - sun) * 0.52, dark * 0.75));
    }
    open = saturate(open);
    if (!alone)
        open *= 0.62 + 0.38 * saturate(p.y / (0.9 * b.r.x));

    float what = hit.y;
    float3 c;
    if (what == SNOW)
        c = snowy(p + i.c1.x * 7, n, open, sun, 0.05, unit);
    else
    {
        float3 base = float3(0.03, 0.033, 0.04);
        float shine = 0, sharp = 20;
        float3 g = p / b.r.z;
        if (what == COAL)
        {
            base = float3(0.035, 0.038, 0.045) * (0.6 + 0.8 * bumps(g * 14));
            shine = 0.55;
            sharp = 26;
        }
        else if (what == CARROT)
        {
            base = lerp(float3(0.80, 0.24, 0.02), float3(1.0, 0.42, 0.06), bumps(g * float3(5, 22, 5)));
            shine = 0.12;
        }
        else if (what == WOOD)
            base = lerp(float3(0.11, 0.065, 0.04), float3(0.30, 0.19, 0.115), bumps(g * float3(10, 24, 10)));
        else if (what == FELT)
            base = float3(0.030, 0.033, 0.045) * (0.75 + 0.6 * bumps(g * 30));
        else
        {
            float3 dye = pow(saturate(g_accent.rgb), 1.7);
            base = dye * (0.62 + 0.42 * bumps(g * 26));
            if (what == WOOL)
            {
                // Two pale stripes near its end.
                float3 u = p;
                u.xy = rotate(u.xy, b.lean);
                float y = (u.y - b.neck) / b.r.z;
                float x = u.x / b.r.z;
                if (x > 0.02 && ((y < -1.02 && y > -1.12) || (y < -1.20 && y > -1.30)))
                    base = float3(0.86, 0.87, 0.88) * (0.75 + 0.3 * bumps(g * 26));
            }
        }
        float d = saturate(dot(n, SUN));
        float3 light = WARM * d * sun * 1.75 + SKY * open * (0.55 + 0.35 * n.y) + float3(0.8, 0.88, 1.0) * open * 0.30 * saturate(0.4 - 0.6 * n.y);
        c = base * light;
        float3 h = normalize(SUN + EYE);
        c += shine * pow(saturate(dot(n, h)), sharp) * (0.35 + 0.65 * sun);
        // Fuzz, and frost: both catch the light at grazing angles.
        float rim = pow(1 - saturate(dot(n, EYE)), 3);
        c += rim * open * (what == FELT || what == WOOL ? 0.16 : 0.05) * float3(0.8, 0.9, 1.0);
        // Snow that has stayed where it could lie.
        float dust = smoothstep(0.55, 0.95, n.y + 0.5 * (bumps(g * 9) - 0.5)) * (what == WOOD || what == FELT || what == WOOL ? 0.85 : 0.15);
        c = 1 - exp(-c * 1.6);
        c = lerp(c, snowy(p, n, open, sun, 0, unit), dust);
    }
    return premul(float4(saturate(c), 1), cover);
}

float4 ps_man(Varying i) : SV_Target
{
    // Coal on snow has hard edges: where pixels are large, two looks per pixel.
    float2 px = i.px;
    int looks = g_view.w < 1.5 ? 2 : 1;
    float4 sum = 0;
    if (i.q.w == SHADE)
        looks = 1;
    [loop] for (int l = 0; l < looks; l++)
    {
        i.px = px + (looks == 1 ? 0 : l == 0 ? float2(-0.25, 0.25) : float2(0.25, -0.25));
        sum += man(i);
    }
    return sum / looks;
}
