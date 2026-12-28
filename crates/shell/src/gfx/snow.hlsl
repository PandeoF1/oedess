
// Snow. Read after shader.hlsl, and only compiled once it snows.
//
// All of it is a small world in three dimensions, seen from the front and a little from above, without perspective: x to the
// right, y up, z towards the eye, in pixels. A bank is a surface over its shelf, that each pixel looks for from the front to the
// back. Balls and snowmen are solids that it walks up to. One sun, on the left; the sky does the rest, and it is blue.

Texture2D<float> t_high : register(t5);
Texture3D<float> t_dice : register(t6);
SamplerState s_again : register(s1);

static const float FLAKE = 11, BANK = 12, BALL = 13, LUMP = 14, PUFF = 15, MAN = 16, HAT = 17, SHADE = 18;

// See TILT and RISE in snow/bank.rs, and HIGH in gfx/device.rs.
static const float2 VIEW = float2(0.42, 0.9075);
static const float HIGH = 512;

static const float3 EYE = float3(0, VIEW.x, VIEW.y);
static const float3 SUN = normalize(float3(-0.66, 0.60, 0.36));
static const float3 WARM = float3(1.0, 0.955, 0.88);
static const float3 SKY = float3(0.47, 0.62, 0.95);

Varying vs_snow(Inst i, uint id : SV_VertexID)
{
    Varying o;
    o.px = i.rect.xy + i.rect.zw * float2(id & 1, id >> 1);
    o.pos = float4(o.px.x * g_view.x - 1, 1 - o.px.y * g_view.y, 0, 1);
    o.rect = i.rect;
    o.aux = i.aux;
    o.c0 = i.c0;
    o.c1 = i.c1;
    o.p = i.p;
    o.q = i.q;
    return o;
}

// ---- Noise

float rough(float3 p)
{
    p = frac(p * 0.1031);
    p += dot(p, p.zyx + 31.32);
    return frac((p.x + p.y) * p.z);
}

float3 rough3(float3 p) { return float3(rough(p), rough(p + 17.17), rough(p + 41.7)); }

// Smooth, 0..1, a bump per unit. The dice were thrown beforehand: see `Gfx::make_snow`.
float bumps(float3 p)
{
    float3 i = floor(p), f = p - i;
    return t_dice.SampleLevel(s_again, (i + f * f * (3 - 2 * f) + 0.5) / 32, 0);
}

float cloudy(float3 p)
{
    float v = 0, k = 0.5;
    [unroll] for (int i = 0; i < 4; i++)
    {
        v += bumps(p) * k;
        p = p * 2.13 + 7.1;
        k *= 0.5;
    }
    return v;
}

// How much the skin of settled snow stands out there. `p` in units: lumps the size of a finger, crumbs, and grain.
float crumbs(float3 p)
{
    return (bumps(p * 0.085) - 0.5) * 2.6 + (bumps(p * 0.23) - 0.5) * 1.3 + (bumps(p * 0.62) - 0.5) * 0.55;
}

// ---- Light

// What snow sends back. `open`: how much of the sky it sees. `sun`: how much of the sun. `thin`: how much light comes through it.
float3 snowy(float3 at, float3 n, float open, float sun, float thin, float unit)
{
    // Light goes in, wanders, and comes out elsewhere: the edge between day and night is soft, and blue goes further than red.
    float d = dot(n, SUN);
    float3 day = saturate((d + float3(0.16, 0.21, 0.32)) / float3(1.16, 1.21, 1.32));
    float3 lit = pow(max(sun, 0.0001), float3(1.25, 1.05, 0.80));
    float3 c = WARM * day * lit * 1.02;
    c += SKY * open * (0.44 + 0.22 * n.y);
    // From the snow around.
    c += float3(0.80, 0.88, 1.0) * open * 0.12 * saturate(0.6 - 0.6 * n.y);
    c += float3(0.62, 0.80, 1.0) * thin * 0.30;
    // Some of its crystals are little mirrors. They go on and off as the pointer moves, that carries a light of its own.
    float2 px = float2(at.x, at.y);
    float3 lamp = normalize(SUN + float3((g_lamp.xy - px) * float2(1, -1) / (520 * g_view.w), 0) * 0.55);
    float3 halfway = normalize(lamp + EYE);
    float3 cell = at / (1.25 * unit);
    float3 h = rough3(floor(cell));
    float3 facet = normalize((h * 2 - 1) + n * 0.55);
    float2 in_cell = frac(cell.xy) - 0.5;
    float glint = smoothstep(0.972, 0.998, dot(facet, halfway)) * saturate(1.15 - 2.2 * length(in_cell));
    c = 1 - exp(-c * 2.45);
    return c + glint * (0.25 + 0.75 * sun) * 0.85;
}

// What is left of the light in a shadow on the snow.
static const float4 SHADOW = float4(0.05, 0.10, 0.24, 1);

// ---- Banks
//
// aux: where its heights are in the texture, in texels, and how many. p: its left end, its edge, the width of a column, one unit.

struct Bank
{
    float4 tile;
    float left, edge, column, unit;
    bool ground;
};

float heights(Bank b, float x, float row)
{
    // Smoother than a straight line from one to the next: two looks that amount to four.
    float t = clamp((x - b.left) / b.column, 0.5, b.tile.z - 0.5) - 0.5;
    float i = floor(t), f = t - i;
    float w0 = (1 - f) * (1 - f) * (1 - f) / 6, w1 = (4 - 6 * f * f + 3 * f * f * f) / 6;
    float w3 = f * f * f / 6, w2 = 1 - w0 - w1 - w3;
    float a = i - 1 + w1 / (w0 + w1), c = i + 1 + w3 / (w2 + w3);
    float2 at = clamp(float2(a, c), 0, b.tile.z - 1) + 0.5 + b.tile.x;
    float y = b.tile.y + row;
    uint w, h;
    t_high.GetDimensions(w, h);
    float2 k = 1.0 / float2(w, h);
    float v = lerp(t_high.SampleLevel(s_linear, float2(at.y, y) * k, 0), t_high.SampleLevel(s_linear, float2(at.x, y) * k, 0), w0 + w1);
    return v * HIGH;
}

// How far back it goes at x.
float reach(Bank b, float x) { return max(heights(b, x, b.tile.w + 1.5), 0.01); }

// How high it is at most at x, whatever the row.
float tallest(Bank b, float x) { return heights(b, x, b.tile.w + 2.5); }

// Its lip: how far it leans out over the edge, and how low it hangs.
float2 lip(Bank b, float x, float high)
{
    if (b.ground)
        return 0;
    float k = x / b.unit;
    float a = bumps(float3(k * 0.045, 3.1, b.left * 0)), c = bumps(float3(k * 0.075, 9.7, 0));
    return high * float2(0.34 + 0.34 * a, 0.10 + 0.75 * c * c);
}

// Round at both ends too.
float ends(Bank b, float x)
{
    if (b.ground)
        return 1;
    float e = saturate(min(x - b.left, b.left + b.tile.z * b.column - x) / (11 * b.unit));
    return sqrt(e * (2 - e));
}

// How high the snow is at x, z. Far below where there is none. On a window, 0 is its edge, and the lip is before it. The foot of a
// monitor goes on towards the eye.
float skin(Bank b, float x, float z, float back)
{
    float t = (b.ground ? 0.5 : 1) + (b.ground ? z : min(z, 0)) / back;
    float high = heights(b, x, clamp(t * b.tile.w, 0.5, b.tile.w - 0.5)) * ends(b, x);
    float2 l = lip(b, x, high);
    float q = max(z, 0) / max(l.x, 0.01);
    float over = (high + l.y) * sqrt(saturate(1 - q * q)) - l.y;
    // Round at the back too: it does not end like a wall.
    float r = saturate(t / (b.ground ? 0.42 : 0.30));
    float lies = high * sqrt(r * (2 - r));
    return t < 0 ? -1000 : b.ground || z <= 0 ? lies : q >= 1 ? -1000 : over;
}

struct Found
{
    float3 at;     // y from the edge of the shelf
    float near;    // z, or far behind when there is nothing
    float miss;    // how close it came otherwise, in pixels
};

// Looks along the line of sight of a pixel, from the front to the back.
Found look(Bank b, float2 px)
{
    float x = px.x, v = b.edge - px.y;
    float back = reach(b, x), rise = VIEW.x / VIEW.y;
    float first = heights(b, x, b.tile.w - 0.5);
    float2 out_ = lip(b, x, first * ends(b, x));
    // On the ground, from where the line of sight is above all snow.
    float front = b.ground ? max(0.5 * back, (tallest(b, x) + 4 * b.unit - v / VIEW.y) / rise) : out_.x;
    float last = b.ground ? -0.5 * back : -back;
    float z0 = front, was = 1, over = 1000, best = 0, hit = 0;
    bool found = false;
    int steps = b.ground ? 34 : 18;
    [loop] for (int i = 0; i <= steps; i++)
    {
        float z = lerp(front, last, (float)i / steps);
        float y = v / VIEW.y + z * rise;
        // Below the edge there is only the window, and below the lip nothing at all.
        if (!b.ground && y < (z <= 0 ? -0.5 : -out_.y))
        {
            over = min(over, (z <= 0 ? 0 : -out_.y) - y);
            break;
        }
        float d = y - skin(b, x, z, back);
        if (d < over)
        {
            over = d;
            best = z;
        }
        if (d <= 0)
        {
            hit = i == 0 ? z : lerp(z, z0, saturate(d / (d - was)));
            found = true;
            break;
        }
        z0 = z;
        was = d;
    }
    Found o;
    o.miss = found ? 0 : over * VIEW.y;
    if (!found)
        hit = best;
    o.at = float3(x, v / VIEW.y + hit * rise, hit);
    o.near = found ? hit : -10000;
    return o;
}

float3 slope(Bank b, float x, float z, float back)
{
    float e = b.column * 0.8, f = min(max(back / b.tile.w, 1), 6 * b.unit) * 0.7;
    float v[5];
    [loop] for (int k = 0; k < 5; k++)
    {
        float2 d = float2(k == 1 ? e : k == 2 ? -e : 0, k == 3 ? f : k == 4 ? -f : 0);
        v[k] = skin(b, x + d.x, z + d.y, reach(b, x + d.x));
    }
    float here = v[0];
    float2 dx = float2(v[1], v[2]), dz = float2(v[3], v[4]);
    // Off the end of it: the slope up to there goes on.
    dx = max(dx, here - 3 * e);
    dz = max(dz, here - 4 * f);
    return normalize(float3(-(dx.x - dx.y) / (2 * e), 1, -(dz.x - dz.y) / (2 * f)));
}

// How much of the sun gets there over the snow around.
float sunlight(Bank b, float3 at)
{
    float sun = 1;
    [loop] for (int k = 1; k <= 7; k++)
    {
        float s = (k * k * 0.55 + k * 1.2) * b.unit;
        float3 p = at + SUN * s;
        float back = reach(b, p.x);
        float over = skin(b, p.x, b.ground ? p.z : min(p.z, 0), back) - p.y;
        sun = min(sun, saturate(0.62 - over / (0.22 * s + 0.9 * b.unit)));
    }
    return smoothstep(0, 0.62, sun);
}

// Hollows see less of the sky.
float openness(Bank b, float3 at, float back)
{
    float r = 11 * b.unit, z = b.ground ? at.z : min(at.z, 0);
    float around = 0;
    [loop] for (int k = 0; k < 6; k++)
    {
        float2 d;
        sincos(k * 1.0472 + 0.4, d.y, d.x);
        float x = at.x + d.x * r;
        around += max(skin(b, x, b.ground ? z + d.y * r : clamp(z + d.y * r, -back, 0), reach(b, x)) - at.y, -r) / r;
    }
    return saturate(0.92 - 0.42 * around / 6 * 2.2);
}

float4 bank(Varying i)
{
    Bank b;
    b.tile = i.aux;
    b.left = i.p.x; b.edge = i.p.y; b.column = i.p.z; b.unit = i.p.w;
    b.ground = i.q.x > 0;
    float2 px = i.px;
    float end = min(px.x - b.left, b.left + b.tile.z * b.column - px.x);
    if (end < 0)
        return 0;
    // The grain goes with the window it lies on.
    float3 local = float3(-b.left, 0, 0);
    Found f = look(b, px);
    float back = reach(b, px.x);
    float edge = heights(b, px.x, b.tile.w - 0.5) * ends(b, px.x);
    float4 under = 0;
    if (!b.ground && f.near < -5000 && px.y > b.edge - 2)
    {
        // Its shadow on the window, further to the right the lower it falls.
        float down = px.y - b.edge;
        float high = heights(b, px.x - down * 0.5, b.tile.w - 0.5) * ends(b, px.x - down * 0.5);
        float2 l = lip(b, px.x - down * 0.5, high);
        float below = down - l.y * VIEW.y * 0.8 - l.x * VIEW.x;
        float soft = 3 * b.unit + 0.42 * high;
        under = float4(0.02, 0.04, 0.09, 1) * 0.50 * exp(-max(below, 0) / soft) * saturate(high / (5 * b.unit));
    }
    float cover = f.near > -5000 ? 1 : saturate(1 - f.miss / 1.1);
    float thick = tallest(b, px.x) * ends(b, px.x);
    cover *= smoothstep(0.35, 2.2, thick / b.unit) * (b.ground ? 1 : saturate(end / (1.5 * b.unit)));
    if (cover <= 0)
        return under;
    float3 at = f.at;
    float3 n = slope(b, at.x, at.z, back);
    bool hangs = !b.ground && (at.z > 0 || at.y < 0);
    if (hangs)
    {
        // The lip is a quarter of an ellipse.
        float2 l = lip(b, at.x, edge);
        float q = saturate(at.z / max(l.x, 0.01));
        float round = sqrt(max(1 - q * q, 0.0));
        float3 m = float3(n.x * 0.6, round / max(edge + l.y, 0.01), q / max(l.x, 0.01));
        n = normalize(float3(m.x * length(m.yz), m.yz));
    }
    // The skin is not smooth: it is pushed out along its normal, and the light sees that.
    float3 g = (at + local) / b.unit;
    float e = 0.9;
    float c0 = crumbs(g);
    float3 d = float3(crumbs(g + float3(e, 0, 0)), crumbs(g + float3(0, e, 0)), crumbs(g + float3(0, 0, e))) - c0;
    d /= e;
    float fresh = saturate(thick / (9 * b.unit));
    n = normalize(n - (d - dot(d, n) * n) * 0.62 * fresh);
    if (f.near < -5000 || f.miss > 0)
        cover *= saturate(0.7 + 0.5 * c0);
    float sun = 1, open = 1;
    if (hangs)
    {
        // Nothing stands before the lip. Its lower side turns away from the light, and gets what the window sends back.
        // A thin one has no lower side to speak of.
        float low = saturate(-at.y / max(lip(b, at.x, edge).y, 3 * b.unit));
        sun = 1 - 0.85 * low;
        open = 0.92 - 0.50 * low;
    }
    else
    {
        sun = sunlight(b, at + n * 1.2 * b.unit);
        open = openness(b, at, back);
        // There is not enough of it on a window for the dark to gather.
        if (!b.ground)
        {
            sun = max(sun, 0.55);
            open = max(open, 0.70);
        }
    }
    open *= saturate(0.86 + 0.16 * c0);
    // The lip is thin, and the sun behind it.
    float thin = hangs ? saturate(at.z / max(lip(b, at.x, edge).x, 0.01)) * 0.55 : saturate(1 - thick / (16 * b.unit)) * 0.5;
    float3 c = snowy(float3(at.x + local.x, at.y, at.z), n, open, sun, thin, b.unit);
    if (b.ground)
    {
        // Towards the back it is lost in the air.
        float far = saturate(0.5 - at.z / back);
        cover *= 1 - smoothstep(0.80, 1.0, far) * 0.75;
    }
    return premul(float4(saturate(c), 1), cover) + under * (1 - cover);
}

// ---- Balls

// aux and p: the bank it is on, if any. c0: middle on the screen, radius, how far it has turned. c1: how far back its middle is,
// which one it is, how high off the snow it is.
float3 place(float2 px, float edge, float z)
{
    float v = edge - px.y;
    return float3(px.x, v / VIEW.y + z * VIEW.x / VIEW.y, z);
}

float ball_skin(float3 p, float r, float unit, float2x2 turn, float own)
{
    p.xy = mul(turn, p.xy);
    float3 g = p / unit + own * 13.7;
    // Packed by hand: large flats, then crumbs.
    return length(p) - r + r * 0.10 * (0.5 - bumps(p / r * 1.9 + own * 5.1)) + 0.9 * unit * (0.5 - bumps(g * 0.16)) * 2 + 0.75 * unit * (0.5 - bumps(g * 0.42));
}

// The shadows of all come before the first of them, so that none falls on a neighbour that stands beside it.
float4 ball(Varying i, bool small)
{
    float unit = i.p.w, r = i.c0.z, own = i.c1.y;
    Bank b;
    b.tile = i.aux;
    b.left = i.p.x; b.edge = i.p.y; b.column = i.p.z; b.unit = unit;
    b.ground = i.q.x > 0;
    float3 middle = place(i.c0.xy, b.edge, i.c1.x);
    Found f;
    f.near = -10000;
    f.at = 0;
    f.miss = 0;
    if (!small && b.tile.w > 0 && min(i.px.x - b.left, b.left + b.tile.z * b.column - i.px.x) > 0)
        f = look(b, i.px);
    if (i.q.y > 0)
    {
        if (f.near < -5000)
            return 0;
        // What it keeps from the light: all around, and behind it.
        float3 to = middle - f.at;
        float far = length(to);
        float dark = saturate(to.y / far) * r * r / (far * far) * 0.85 * smoothstep(2.6 * r, 1.2 * r, far);
        float along = dot(to, SUN), miss = length(to - SUN * along);
        float shade = along > 0 ? smoothstep(r * 1.18, r * 0.62, miss) : 0;
        return SHADOW * saturate(max(shade * 0.52, dark * 0.75));
    }
    float2 off = (i.px - i.c0.xy) * float2(1, -1);
    float most = r * 1.08 + 1.5 * unit;
    float side = dot(off, off);
    if (side > most * most)
        return 0;
    float2x2 turn = { cos(i.c0.w), -sin(i.c0.w), sin(i.c0.w), cos(i.c0.w) };
    float3 from = float3(off.x, off.y * VIEW.y, -off.y * VIEW.x);
    // Towards the eye is ahead: this starts there and walks in.
    float t = sqrt(most * most - side), close = 1000, passed = t;
    [loop] for (int k = 0; k < 14; k++)
    {
        float d = ball_skin(from + EYE * t, r, unit, turn, own);
        if (d < close)
        {
            close = d;
            passed = t;
        }
        t -= d * 0.85;
        if (d < 0.15 || t < -most)
            break;
    }
    float cover = saturate(1 - close / 1.1);
    float3 p = from + EYE * passed;
    // The snow in front of it hides its foot.
    if (f.near > -5000)
        cover *= smoothstep(-1.5 * unit, 1.5 * unit, middle.z + p.z - f.near + (bumps(f.at / unit * 0.5) - 0.5) * 3 * unit);
    if (cover <= 0)
        return 0;
    float3 n = 0;
    [loop] for (int v = 0; v < 4; v++)
    {
        float3 e = float3(v == 0 || v == 3 ? 1 : -1, v >= 2 ? 1 : -1, v == 1 || v == 3 ? 1 : -1);
        n += e * ball_skin(p + e * 0.8 * max(unit, 1), r, unit, turn, own);
    }
    n = normalize(n);
    float3 s = float3(mul(turn, p.xy), p.z);
    // Its own hollows, and the ground close by.
    float open = saturate(0.86 + 0.5 * (length(p) / r - 1) * 9) * (0.66 + 0.34 * saturate(1 + p.y / r));
    return premul(float4(saturate(snowy(s + own * 91, n, open, saturate(1 + 3 * dot(n, SUN)), 0.1, unit)), 1), cover);
}

// ---- In the air

// c0: colour. p: radius, how much of that is blur, and the way it covers while the eye blinks. q: its own number, how it is turned.
float4 flake(Varying i)
{
    float2 off = i.px - i.rect.xy - i.rect.zw * 0.5;
    float r = i.p.x, soft = i.p.y;
    float2 way = i.p.zw;
    float len = length(way);
    float2 dir = len > 0.001 ? way / len : float2(1, 0);
    float along = dot(off, dir);
    // Smeared by its speed.
    float2 q = float2(along - clamp(along, -len * 0.5, len * 0.5), dot(off, float2(-dir.y, dir.x)));
    float l = length(q);
    float own = i.q.x;
    float ink;
    float3 c = i.c0.rgb;
    if (soft > r * 0.8)
    {
        // Out of focus: hardly more than a breath.
        float R = r + soft;
        ink = 1 - smoothstep(R * 0.30, R, l);
    }
    else
    {
        // A tuft: several crystals that hold on to each other, never twice the same.
        float a = atan2(q.y, q.x) + i.q.y;
        float3 s = float3(cos(a), sin(a), own * 40);
        float edge = 1 + (r > 1.5 ? 0.75 * (bumps(float3(s.xy * 1.7, s.z)) - 0.5) + 0.7 * (bumps(float3(s.xy * 4.5, s.z + 9)) - 0.5) : 0);
        float R = r * edge;
        ink = 1 - smoothstep(R - max(0.6, 0.45 * r) - soft, R + 0.7 + soft, l);
        float inside = bumps(float3(q / max(r, 1) * 2.4, own * 90));
        ink *= r > 1.5 ? 0.80 + 0.40 * inside : 1;
        // Lit from the left like all the rest.
        c *= lerp(1, saturate(0.93 + 0.18 * dot(q, SUN.xy * float2(1, -1)) / max(r, 1) * float3(1, 0.8, 0.4)), saturate(r - 1));
    }
    // What stays under the smear is spread over its length.
    ink *= (2 * r + soft) / (2 * r + soft + len * 0.8);
    // On something white only its shadow tells it apart.
    float halo = (1 - smoothstep(r, r * 1.6 + 1.6 + soft, l)) * i.p.x / (i.p.x + 0.6) * 0.16 * (soft > r * 0.8 ? 0 : 1);
    float4 o = premul(float4(saturate(c), saturate(i.c0.a)), saturate(ink));
    return o + float4(0.18, 0.26, 0.44, 1) * halo * i.c0.a * (1 - o.a);
}

// Powder. c0: middle and radius, how thick. c1: age 0..1, its own number.
float4 puff(Varying i)
{
    float R = i.c0.z;
    float2 off = (i.px - i.c0.xy) / R * float2(1, -1);
    float side = dot(off, off);
    if (side >= 1)
        return 0;
    float half_way = sqrt(1 - side);
    float left = 1, light = 0;
    const int N = 9;
    float ds = 2 * half_way / N;
    float jitter = noise(i.px);
    [loop] for (int k = 0; k < N; k++)
    {
        float3 p = float3(off, half_way - (k + jitter) * ds);
        float3 g = p * 1.9 + i.c1.y * 37 + float3(0, -i.c1.x * 0.9, i.c1.x * 0.7);
        float fall = 1 - length(p);
        float thick = saturate(fall * 1.5 + cloudy(g) * 1.5 - 0.98 - 0.35 * i.c1.x);
        if (thick > 0.001)
        {
            float shade = saturate((1 - length(p + SUN * 0.3)) * 1.5 + cloudy(g + SUN * 0.55) * 1.5 - 0.98 - 0.35 * i.c1.x);
            float through = exp(-thick * ds * 3.4 * i.c0.w);
            light += left * (1 - through) * exp(-shade * 0.7);
            left *= through;
        }
    }
    float a = 1 - left;
    if (a < 0.003)
        return 0;
    float day = light / a;
    float fade = saturate(1 - i.c1.x) * saturate(i.c1.x * 14);
    float3 c = lerp(float3(0.58, 0.71, 0.93), float3(0.95, 0.98, 1.0), saturate(day * 1.2));
    return float4(c, 1) * a * fade;
}

float4 ps_snow(Varying i) : SV_Target
{
    float kind = i.q.w;
    if (kind == FLAKE)
        return flake(i);
    if (kind == PUFF)
        return puff(i);
    if (kind == BANK)
        return bank(i);
    return ball(i, kind == LUMP);
}
