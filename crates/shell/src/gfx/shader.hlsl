// Everything oedess draws goes through this file: one instanced quad per shape, two pixel shaders.
//
//   ps_ui     flat things: rounded shapes, outlines, shadows, text and icons.
//   ps_glass  the lens: it reads the picture behind the window and bends it.
//   ps_blur   prepares that picture, once per wallpaper (or once per changed frame in live mode).

cbuffer Frame : register(b0)
{
    float4 g_view;      // xy: 2 / size of the target, z: seconds, w: device pixels per DIP
    float4 g_backdrop;  // uv = pixel * zw + xy
    float4 g_lamp;      // the pointer: xy = pixel, z = strength, w = whether the glass reflects it
    float4 g_accent;
};

Texture2D<float4> t_sharp : register(t0);
Texture2D<float4> t_blur : register(t1);
Texture2D<float4> t_atlas : register(t2);
Texture2DArray<float4> t_icons : register(t3);
Texture2D<float4> t_mid : register(t4);
Texture2DArray<float4> t_cards : register(t7);
Texture2DArray<float4> t_large : register(t8);
SamplerState s_linear : register(s0);

// See `Light` in style.rs.
static const float LIGHT_CLEAR = 1, LIGHT_AURORA = 2;
static const float KIND_FILL = 0, KIND_STROKE = 1, KIND_SHADOW = 2, KIND_TEXT = 3, KIND_ICON = 4, KIND_CURVE = 6;

struct Inst
{
    float4 rect : RECT;   // x, y, w, h in pixels
    float4 aux : AUX;     // atlas or icon uv; second body for glass and shadows
    float4 c0 : COLORA;
    float4 c1 : COLORB;
    float4 p : PARAMA;    // corner radius, then per kind
    float4 q : PARAMB;    // per kind, w = kind
};

struct Varying
{
    float4 pos : SV_Position;
    float2 px : PIXEL;
    nointerpolation float4 rect : RECT;
    nointerpolation float4 aux : AUX;
    nointerpolation float4 c0 : COLORA;
    nointerpolation float4 c1 : COLORB;
    nointerpolation float4 p : PARAMA;
    nointerpolation float4 q : PARAMB;
};

Varying vs_main(Inst i, uint id : SV_VertexID)
{
    float2 corner = float2(id & 1, id >> 1);
    float4 r = float4(i.rect.xy, i.rect.xy + i.rect.zw);
    float grow = 1;
    if (i.q.w == KIND_SHADOW || i.q.w > KIND_ICON)
    {
        if (i.aux.z > 0)
            r = float4(min(r.xy, i.aux.xy), max(r.zw, i.aux.xy + i.aux.zw));
        grow = i.q.w == KIND_SHADOW ? i.p.y * 2 + abs(i.p.z) : 1;
    }
    float2 px = lerp(r.xy - grow, r.zw + grow, corner);
    Varying o;
    o.pos = float4(px.x * g_view.x - 1, 1 - px.y * g_view.y, 0, 1);
    o.px = px;
    o.rect = i.rect;
    o.aux = i.aux;
    o.c0 = i.c0;
    o.c1 = i.c1;
    o.p = i.p;
    o.q = i.q;
    return o;
}

// Signed distance to a rounded rectangle with continuous corners, and its outward normal.
// Small radii use a cubic norm, which eases the curvature in like a superellipse; capsules fall back to true circles.
float body(float2 px, float4 rect, float radius, out float2 n)
{
    float2 h = rect.zw * 0.5;
    float2 p = px - rect.xy - h;
    float2 s = float2(p.x < 0 ? -1 : 1, p.y < 0 ? -1 : 1);
    float m = min(h.x, h.y);
    float k = 2 + saturate((1 - radius / max(m, 0.001)) * 2.5);
    float r = min(m, radius * (1 + 0.25 * (k - 2)));
    float2 q = abs(p) - h + r;
    if (q.x > 0 && q.y > 0)
    {
        float l = pow(pow(q.x, k) + pow(q.y, k), 1 / k);
        float2 g = pow(q / l, k - 1);
        float gl = length(g);
        n = g / gl * s;
        return (l - r) / gl;
    }
    n = q.x > q.y ? float2(s.x, 0) : float2(0, s.y);
    return max(q.x, q.y) - r;
}

// The same with corners that are arcs of circles: seen from inside, the others have a crease along the diagonal.
float plain(float2 px, float4 rect, float radius, out float2 n)
{
    float2 h = rect.zw * 0.5;
    float2 p = px - rect.xy - h;
    float2 s = float2(p.x < 0 ? -1 : 1, p.y < 0 ? -1 : 1);
    float r = min(min(h.x, h.y), radius);
    float2 q = abs(p) - h + r;
    float l = length(max(q, 0));
    n = q.x > 0 && q.y > 0 ? q / max(l, 0.001) * s : q.x > q.y ? float2(s.x, 0) : float2(0, s.y);
    return l + min(max(q.x, q.y), 0) - r;
}

// One or two bodies melted together: `reach` is how close they must be before a neck forms.
float bodies(float2 px, float4 a, float4 b, float radius, float reach, out float2 n)
{
    float d = body(px, a, radius, n);
    if (b.z <= 0)
        return d;
    float2 nb;
    float e = body(px, b, radius, nb);
    float h = saturate(0.5 + 0.5 * (e - d) / max(reach, 0.001));
    float2 mixed = lerp(nb, n, h);
    n = mixed / max(length(mixed), 0.001);
    return lerp(e, d, h) - reach * h * (1 - h);
}

float luma(float3 c) { return dot(c, float3(0.2126, 0.7152, 0.0722)); }

float noise(float2 p) { return frac(52.9829189 * frac(dot(floor(p), float2(0.06711056, 0.00583715)))); }

float4 premul(float4 c, float k) { return float4(c.rgb, 1) * (c.a * k); }

// The picture of a track, large and out of focus, as something to write on. p.z: above 0 under white text, below under black.
float3 ground(Varying i)
{
    const int TAPS = 24;
    // It covers all of the rectangle, whatever its shape.
    float2 t = 0.5 + ((i.px - i.rect.xy) / i.rect.zw - 0.5) * i.rect.zw / max(i.rect.z, i.rect.w) * 0.86;
    float4 sum = 0;
    [unroll] for (int k = 0; k < TAPS; k++)
    {
        float r = sqrt((k + 0.5) / TAPS);
        float2 at;
        sincos(k * 2.399963, at.y, at.x);
        float2 uv = clamp(t + at * r * 0.22, 0.06, 0.94);
        sum += exp(-1.2 * r * r) * t_icons.SampleLevel(s_linear, float3(i.aux.xy + uv * i.aux.zw, i.q.x), 3);
    }
    float3 c = sum.rgb / max(sum.a, 0.001);
    c = saturate(lerp(luma(c), c, 1.35));
    // As for glass, colours keep their hue: only the brightness gives way, until the text can be read.
    const float most = 0.44;
    float v = saturate((i.px.y - i.rect.y) / i.rect.w);
    float x = i.p.z > 0 ? luma(c) : 1 - luma(c);
    float dim = most * (1 - exp(-x / most)) / max(x, 0.001) * lerp(1, 0.84, v);
    c = i.p.z > 0 ? c * dim : 1 - (1 - c) * dim;
    return saturate(c + (noise(i.px) - 0.5) / 255);
}

// One piece of a curve, and the light that falls from it. p: how far below the top it starts and ends, and how steep it is there;
// q: width of the line, strength of the light. The pieces share no column of pixels: they would show where they meet.
float4 curve(Varying i)
{
    const int TAPS = 4;
    float2 at = i.px - i.rect.xy;
    if (at.x < 0 || at.x > i.rect.z)
        return 0;
    float ink = 0;
    [unroll] for (int k = 0; k < TAPS; k++)
    {
        float t = saturate((at.x + (k + 0.5) / TAPS - 0.5) / i.rect.z);
        float u = 1 - t;
        float y = u * u * (1 + 2 * t) * i.p.x + t * t * (1 + 2 * u) * i.p.y + t * u * (u * i.p.z - t * i.p.w);
        float steep = (6 * t * u * (i.p.y - i.p.x) + u * (1 - 3 * t) * i.p.z + t * (3 * t - 2) * i.p.w) / i.rect.z;
        // On a slope the line covers more of the column.
        float body = saturate(i.q.x * 0.5 * sqrt(1 + steep * steep) + 0.5 - abs(at.y - y));
        float fall = saturate(at.y - y + 0.5) * saturate((i.rect.w - at.y) / max(i.rect.w - y, 1)) * i.q.y;
        ink += max(body, fall) / TAPS;
    }
    return premul(lerp(i.c0, i.c1, saturate(at.x / i.rect.z)), ink);
}

float4 ps_ui(Varying i) : SV_Target
{
    float2 n;
    float kind = i.q.w;
    if (kind == KIND_TEXT)
    {
        float2 uv = i.aux.xy + (i.px - i.rect.xy) / i.rect.zw * i.aux.zw;
        // The quad is one pixel larger than the glyphs; the atlas keeps a gutter of the same size.
        float4 s = t_atlas.SampleLevel(s_linear, uv, 0);
        // An emoji keeps its colours.
        return i.q.x > 0 ? s * i.c0.a : premul(i.c0, s.a);
    }
    if (kind == KIND_SHADOW && i.q.x > 0)
    {
        // A light without an edge. The noise keeps so slow a slope from showing its steps.
        float2 v = (i.px - i.rect.xy) / i.rect.zw * 2 - 1;
        float k = saturate(1 - dot(v, v));
        float noise = frac(52.9829189 * frac(dot(i.px, float2(0.06711056, 0.00583715)))) - 0.5;
        return premul(i.c0, saturate(k * k * (3 - 2 * k) + noise / 90 * k));
    }
    if (kind == KIND_SHADOW)
    {
        // p: radius, blur, vertical offset, reach of the neck
        float outside = bodies(i.px, i.rect, i.aux, i.p.x, i.p.w, n);
        float d = bodies(i.px - float2(0, i.p.z), i.rect, i.aux, i.p.x, i.p.w, n);
        float f = saturate(0.5 - d / (2 * i.p.y));
        return premul(i.c0, f * f * saturate(outside + 0.5));
    }
    if (kind == KIND_CURVE)
        return curve(i);
    float d = body(i.px, i.rect, i.p.x, n);
    float cover = saturate(0.5 - d);
    if (kind == KIND_STROKE)
        return premul(i.c0, saturate(cover - saturate(0.5 - d - i.p.y)));
    if (kind == KIND_ICON && i.q.y > 0)
    {
        // The cover of a record, as it is. q: slice, which array, its pixels in one of the screen.
        float3 at = float3((i.px - i.rect.xy) / i.rect.zw, i.q.x);
        float level = max(log2(i.q.z) - 0.35, 0);
        float4 c;
        [branch] if (i.q.y > 1)
            c = t_large.SampleLevel(s_linear, at, level);
        else
            c = t_cards.SampleLevel(s_linear, at, level);
        return c * (i.c0.a * cover);
    }
    if (kind == KIND_ICON && i.p.z != 0)
        return premul(float4(ground(i), 1), cover * i.c0.a);
    if (kind == KIND_ICON)
    {
        // p: radius (0 = keep the icon's own outline), glyph amount (negative: repaint the greys), 0, how far its colours go from its own tile; q: slice,
        // 1 / slice scale; c1: colour of that tile and 1, or its darkest and lightest, 0 and 2 for a picture or 0 for a shape of its own
        float2 t = (i.px - i.rect.xy) / i.rect.zw;
        // Between two reductions, rather the sharper one.
        float4 c = t_icons.SampleBias(s_linear, float3(i.aux.xy + t * i.aux.zw, i.q.x), -0.6);
        c *= all(t >= 0) && all(t <= 1);
        if (i.p.y > 0)
        {
            // Keep only what stands out from the icon's own background, as light on glass.
            float3 flat = c.rgb / max(c.a, 0.001);
            bool dark = luma(i.c0.rgb) < 0.5;
            float4 light;
            if (i.c1.a == 1)
            {
                float far = distance(flat, i.c1.rgb) / max(i.p.w, 0.01);
                light = float4(i.c0.rgb, 1) * (c.a * smoothstep(0.14, 0.78, far));
            }
            else
            {
                // Its own light and shade, from end to end of what the ink can do.
                float span = i.c1.g - i.c1.r;
                float l = saturate((luma(flat) - i.c1.r) / max(span, 0.01));
                if (i.c1.a == 2)
                {
                    // A picture stays one, in shades of the ink.
                    float3 low = dark ? i.c0.rgb : i.c0.rgb * 0.07, high = dark ? 1 : i.c0.rgb;
                    light = float4(lerp(low, high, l), 1) * (c.a * 0.94);
                }
                else
                {
                    // Whichever way round the ink is: with a dark one, what is bright is what gets little of it. All of one shade, it
                    // is all ink.
                    float shade = dark ? 0.95 - 0.70 * l : 0.34 + 0.66 * l;
                    light = float4(i.c0.rgb, 1) * (c.a * lerp(dark ? 0.92 : 1, shade, smoothstep(0.05, 0.2, span)));
                }
            }
            c = lerp(c, light, i.p.y);
        }
        else if (i.p.y < 0)
        {
            // Repaint the greys and leave the colours alone: a white symbol turns dark, its red badge stays red.
            float3 flat = c.rgb / max(c.a, 0.001);
            float chroma = max(flat.r, max(flat.g, flat.b)) - min(flat.r, min(flat.g, flat.b));
            c.rgb = lerp(i.c0.rgb, flat, smoothstep(0.10, 0.35, chroma)) * c.a;
        }
        return c * (i.c0.a * (i.p.x > 0 ? cover : 1));
    }
    float top = i.rect.y;
    if (i.p.y > 0)
    {
        // A liquid. p: how far below the edge its surface is, how high it swells, and where the wave is.
        top += i.p.y + i.p.z * sin(6.2832 * ((i.px.x - i.rect.x) / i.rect.z * 1.15 + i.p.w));
        cover *= saturate(i.px.y - top + 0.5);
    }
    float v = saturate((i.px.y - top) / max(i.rect.y + i.rect.w - top, 1));
    return premul(lerp(i.c0, i.c1, v), cover);
}

// The picture at `px`, blurred over a disc of `radius` pixels. One blur of the right width, never a sharp picture mixed with
// a soft one: the eye reads that as text printed twice. Wide discs look at a reduced picture: a few samples of the whole one
// fall between the letters, or on them, and that shows as a pattern.
float3 hazy(float2 px, float radius)
{
    // A narrow disc is covered with fewer.
    int TAPS = radius < 4 ? 12 : 28;
    float reduced = smoothstep(4, 9, radius);
    float3 sum = 0;
    float weight = 0;
    [loop] for (int k = 0; k < TAPS; k++)
    {
        float r = sqrt((k + 0.5) / TAPS);
        float2 at;
        sincos(k * 2.399963, at.y, at.x);
        float w = exp(-1.6 * r * r);
        float2 uv = (px + at * r * radius) * g_backdrop.zw + g_backdrop.xy;
        float3 c = 0;
        [branch] if (reduced < 1)
            c = t_sharp.SampleLevel(s_linear, uv, 0).rgb;
        [branch] if (reduced > 0)
            c = lerp(c, t_mid.SampleLevel(s_linear, uv, 0).rgb, reduced);
        sum += w * c;
        weight += w;
    }
    return sum / weight;
}

// The colours of an aurora, from the accent of the user to teal and violet and back.
float3 aurora(float x)
{
    const float3 TEAL = float3(0.16, 0.95, 0.74), VIOLET = float3(0.66, 0.36, 1.0);
    float3 w = 0.5 + 0.5 * cos(6.2832 * (x + float3(0, 0.33, 0.67)));
    return (g_accent.rgb * w.x + TEAL * w.y + VIOLET * w.z) / (w.x + w.y + w.z);
}

// What a film of oil makes of white light.
float3 film(float x) { return 0.55 + 0.45 * cos(6.2832 * (x + float3(0, 0.33, 0.67))); }

// Coloured light on dark glass adds up; on light glass it could only be white, so it tints.
float3 shine(float3 c, float3 hue, float k, bool night) { return night ? c + hue * k : c * lerp(1, hue, saturate(k * 1.2)); }

float bell(float x) { return exp(-x * x); }

// Distance to the arrow of the pointer, in DIPs from its tip.
float arrow(float2 p)
{
    const float2 v[7] = { float2(0, 0), float2(0, 16.5), float2(3.8, 12.9), float2(6.3, 18.6), float2(8.7, 17.5), float2(6.2, 12), float2(11.4, 12) };
    float d = dot(p - v[0], p - v[0]);
    float s = 1;
    [unroll] for (int i = 0, j = 6; i < 7; j = i, i++)
    {
        float2 e = v[j] - v[i];
        float2 w = p - v[i];
        float2 b = w - e * saturate(dot(w, e) / dot(e, e));
        d = min(d, dot(b, b));
        bool3 c = bool3(p.y >= v[i].y, p.y < v[j].y, e.x * w.y > e.y * w.x);
        if (all(c) || !any(c))
            s = -s;
    }
    return s * sqrt(d);
}

// The pointer, as the glass shows it from there: how much of it, and how bright. x, y: with the blur of what is around.
float2 pointer(float2 px, float blur)
{
    float d = arrow((px - g_lamp.xy) / g_view.w);
    float soft = max(blur / g_view.w, 0.7);
    return float2(saturate(0.5 - d / (2 * soft)) * g_lamp.z, saturate(0.5 - (d + 1.1) / (2 * soft)));
}

// p: radius, bezel, refraction, how frosted (steps of 0.5 %, 0.5 = enough to read on it) + dispersion
// q: rim, saturation, reach of the neck (below 0: how hollow the middle is), kind. c0: tint. c1: how much of the picture to draw, calm, opacity, which light + how far the gleam is
float4 ps_glass(Varying i) : SV_Target
{
    float2 n;
    float d = bodies(i.px, i.rect, i.aux, i.p.x, i.q.z, n);
    float cover = saturate(0.5 - d) * i.c1.z;
    if (cover <= 0)
        discard;

    float kind = floor(i.c1.w);
    float sweep = saturate(frac(i.c1.w) / 0.96);
    float frost = floor(i.p.w) / 200;
    float fringe = saturate(frac(i.p.w) / 0.96);
    bool night = luma(i.c0.rgb) < 0.5;
    // In DIPs, so that nothing changes with the density of the monitor.
    float2 at = (i.px - i.rect.xy) / g_view.w;
    float depth = max(-d, 0) / g_view.w;
    float facing = dot(n, normalize(float2(-0.62, -0.78)));
    float away = length(i.px - g_lamp.xy) / g_view.w;

    // The edge is a quarter of a circle in cross-section: flat in the middle, vertical at the rim. A ray entering it is
    // pulled towards the centre, more and more as the surface steepens.
    float bezel = max(min(i.p.y, min(i.rect.z, i.rect.w) * 0.5), 0.5);
    // A curved edge wider than the corner is round would fold along the diagonal: what bends light has rounder corners than what
    // one sees.
    float2 m = n;
    float e = d;
    if (bezel > i.p.x)
        e = i.aux.z > 0 ? bodies(i.px, i.rect, i.aux, bezel, i.q.z, m) : plain(i.px, i.rect, bezel * 1.15, m);
    float t = saturate(1 + e / bezel);
    float bend = lerp(1 - sqrt(saturate(1 - t * t)), t * t * t, 0.3);
    // Past 1 the edge, already wider, bends little more.
    float2 pull = -m * bend * bezel * (min(i.p.z, 1) + 0.25 * max(i.p.z - 1, 0)) * 1.5;
    // All of the slab magnifies too, though a long one no more than a short one.
    float2 lens = (i.rect.xy + i.rect.zw * 0.5 - i.px) * 0.045 * i.p.z * i.p.z;
    pull += i.aux.z > 0 ? 0 : lens / (1 + length(lens) / (56 * g_view.w));
    // A hollow is the opposite of a lens: what is behind looks smaller there, and further away. Between both, a ridge.
    float hollow = max(-i.q.z, 0);
    float ridge = 0;
    [branch] if (hollow > 0)
    {
        float small = min(i.rect.z, i.rect.w) * 0.5;
        float dish = smoothstep(0.26, 0.50, saturate(-d / small));
        ridge = 4 * dish * (1 - dish) * hollow;
        // Long ones are hollow across, not along.
        float2 off = i.px - i.rect.xy - i.rect.zw * 0.5;
        off -= clamp(off, small - i.rect.zw * 0.5, i.rect.zw * 0.5 - small);
        pull = lerp(pull, off * 0.85, dish * hollow);
    }

    // What surrounds this point, at large. The glass answers to it, so that it looks the same over night and over snow.
    float3 around = i.c1.x > 0 ? t_blur.SampleLevel(s_linear, i.px * g_backdrop.zw + g_backdrop.xy, 0).rgb : 0.35;
    float bright = luma(around);

    float3 c = 0;
    if (i.c1.x > 0)
    {
        // The rim is thin glass: less frosted than the body.
        const float WIDE = 10 * g_view.w;
        // Never quite sharp: letters bent this much would show the pixels they are made of, and their coloured edges.
        // Clear glass is hardly frosted, unless there is something to read on it.
        float haze = frost * 2;
        float clear = haze < 1 ? lerp(0.08, 0.45, haze) : lerp(0.45, 2, haze - 1);
        float body = lerp(0.08, 2, saturate(haze));
        if (kind == LIGHT_CLEAR)
            body = lerp(clear, body, saturate(i.c1.y * 2 - 1));
        float radius = lerp(body * WIDE, min(2.4 * g_view.w, body * WIDE), smoothstep(0.02, 0.60, bend));
        // Past what a few samples can cover, the picture blurred beforehand takes over.
        float far = saturate(radius / WIDE - 1);
        // Colours part slowly at first: a little of it is already a lot.
        // Mostly where the glass curves: on the letters in the middle it would only look like a bad print.
        float part = 0.16 * fringe * (1 + 2 * fringe) * lerp(0.15, 1, smoothstep(0, 0.12, bend));
        float3 spread = 1 + float3(-1, 0, 1) * part;
        if (far < 1)
        {
            float wide = min(radius, 2 * WIDE);
            c = hazy(i.px + pull, wide);
            [branch] if (length(pull) * part > 0.4)
            {
                c.r = hazy(i.px + pull * spread.r, wide).r;
                c.b = hazy(i.px + pull * spread.b, wide).b;
            }
        }
        if (far > 0)
        {
            float3 soft = t_blur.SampleLevel(s_linear, (i.px + pull) * g_backdrop.zw + g_backdrop.xy, 0).rgb;
            c = lerp(c, soft, far);
        }
        // The pointer is above the glass, and no picture of what is behind has it. It is reflected as if they did.
        [branch] if (g_lamp.z * g_lamp.w > 0 && length(i.px + pull - g_lamp.xy) < 60 * g_view.w)
        {
            float blur = radius * 0.45;
            float2 r = pointer(i.px + pull * spread.r, blur), g = pointer(i.px + pull, blur), b = pointer(i.px + pull * spread.b, blur);
            c = lerp(c, float3(r.y, g.y, b.y), float3(r.x, g.x, b.x));
        }
        c = saturate(lerp(luma(c), c, i.q.y));
        // A thick edge also mirrors what lies next to it.
        [branch] if (kind > 0)
        {
            float2 beside = i.px + m * (bezel * 0.9 - 2 * min(e, 0));
            float3 mirrored = t_mid.SampleLevel(s_linear, beside * g_backdrop.zw + g_backdrop.xy, 0).rgb;
            c = lerp(c, mirrored, 0.42 * smoothstep(0.62, 1, t));
        }
        if (kind == LIGHT_CLEAR)
        {
            // Light gathers in the upper left, all along the inside of the edge, and most where it leaves.
            float gathered = 0.13 * exp(-dot(at, float2(0.35, 0.94)) / 110) + 0.09 * exp(-depth / 9);
            c = shine(c, 1, gathered + 0.20 * pow(saturate(-facing), 1.5) * t * t, night);
        }
        [branch] if (kind == LIGHT_AURORA)
        {
            // Veils that hang from the top, the light that crossed the slab, and the lamp.
            float folds = pow(0.5 + 0.5 * sin(at.x / 61 + 1.7 * sin(at.x / 139) + at.y / 83), 2);
            c = shine(c, aurora(at.x / 540 + at.y / 610), (0.10 + 0.34 * folds) * exp(-at.y / 170), night);
            // By `t`, which is gone where the two sides of the slab meet: a seam would show there.
            c = shine(c, aurora(at.x / 300 - 0.3), 0.55 * pow(saturate(-facing), 1.5) * t * t, night);
            c = shine(c, aurora(at.x / 400 + 0.15), 0.32 * bell(away / 105) * g_lamp.z, night);
        }
        c = saturate(c);
        // See `calmed` in style.rs. Colours keep their hue: only the brightness changes.
        const float legible = 0.56;
        float l = luma(c);
        float x = night ? l : 1 - l;
        float y = lerp(x, legible * (1 - exp(-x / legible)), i.c1.y);
        c = night ? c * (y / max(x, 0.001)) : 1 - (1 - c) * (y / max(x, 0.001));
        c = lerp(c, i.c0.rgb, i.c0.a);
        // Glass scatters a little light of its own: over black, it would be a hole with an outline.
        c = lerp(c, 1, 0.055 * (1 - bright) * (1 - i.c0.a));
        // A slab lit from above: a breath lighter at the top, darker at the foot.
        float v = saturate((i.px.y - i.rect.y) / i.rect.w);
        c = saturate(c + lerp(0.018, -0.016, v) * i.q.x);
        // Its wall is in the shade where the light comes from, and lit on the other side.
        c = saturate(c - ridge * facing * lerp(0.07, 0.13, bright) * i.q.x);
        [branch] if (kind == LIGHT_AURORA && sweep < 1)
        {
            // A gleam crosses the slab as it appears.
            float along = dot(at, float2(0.91, 0.41)) / dot(i.rect.zw / g_view.w, float2(0.91, 0.41));
            float gleam = bell((along - lerp(-0.25, 1.25, sweep)) / 0.13) * sin(3.1416 * sweep);
            c = saturate(c + lerp(1, aurora(along), 0.6) * gleam * 0.30);
        }
    }
    // Nothing can be computed from the blur of the system: a plain veil stands in for all of the above.
    float veil = 1 - (1 - i.c0.a) * (1 - 0.55 * i.c1.y);
    // It scatters light as the rest does: panels start with it, and would come up as dark holes over a dark window.
    float4 glass = lerp(float4(lerp(i.c0.rgb, 1, 0.13 * (1 - i.c0.a)), 1) * veil, float4(c, 1), i.c1.x);

    // Light from the upper left, that crosses the slab and comes out, weaker, on the other side: brightest in these two corners,
    // gone in the others. It takes the colour of the surroundings, and as much strength as they can bear: over a dark place a
    // white line would be all one sees.
    float lit = 0.16 + 0.84 * pow(saturate(facing), 2) + 0.42 * pow(saturate(-facing), 2);
    float edge = saturate(1 + d / (8 * g_view.w));
    float hairline = smoothstep(0, 1, 1 - abs(d + 0.9 * g_view.w) / (1.1 * g_view.w));
    float light = (hairline * lerp(0.36, 0.66, smoothstep(0.02, 0.60, bright)) + edge * edge * edge * 0.10) * lit * i.q.x;
    if (kind == LIGHT_CLEAR)
    {
        // It shines all around, thickest where the light enters and where it leaves.
        lit = 0.26 + 0.98 * pow(saturate(facing), 2.2) + 0.66 * pow(saturate(-facing), 2.2);
        light = (hairline * lerp(0.50, 0.80, smoothstep(0.02, 0.60, bright)) + edge * edge * 0.13) * lit * i.q.x;
    }
    float near = kind == LIGHT_AURORA ? bell(away / 150) * g_lamp.z : 0;
    if (kind == LIGHT_AURORA)
        light = (hairline * (0.42 + 0.30 * lit + 0.55 * near) + edge * edge * (0.12 * lit + 0.05 + 0.30 * near)) * i.q.x;
    light = saturate(light);
    float3 hue = lerp(1, around / max(max(around.r, max(around.g, around.b)), 0.05), 0.30);
    if (kind == LIGHT_AURORA)
        // The film is thinner towards the light: its colour turns with the edge.
    {
        float turn = 0.28 * facing + at.x / 640 + at.y / 470;
        hue = lerp(lerp(film(turn + depth * 0.03), aurora(turn) * 1.35, 0.65), 1, 0.16 + 0.40 * near);
        hue = saturate(hue);
    }
    // Over a bright place the light no longer shows: the far side of the rim, in its own shade, draws the shape instead.
    float shade = edge * edge * (0.5 - 0.5 * facing) * bright * 0.14 * i.q.x;
    glass.rgb *= 1 - shade;
    glass = float4(lerp(glass.rgb, hue, light), lerp(glass.a, 1, light));
    glass.rgb += (noise(i.pos.xy) - 0.5) / 255 * glass.a;
    return glass * cover;
}

// xy = step between taps in uv, z = sigma in taps, w = what to do: 0 = one direction of a blur, n > 0 = the mean of n by n
// taps, for a smaller picture that forgets no pixel, -1 = a plain copy, transparency included
cbuffer Blur : register(b1)
{
    float4 g_blur;
};

struct Screen
{
    float4 pos : SV_Position;
    float2 uv : UV;
};

Screen vs_screen(uint id : SV_VertexID)
{
    Screen o;
    o.uv = float2((id << 1) & 2, id & 2);
    o.pos = float4(o.uv * float2(2, -2) + float2(-1, 1), 0, 1);
    return o;
}

float4 ps_blur(Screen i) : SV_Target
{
    if (g_blur.w < 0)
        return t_sharp.SampleLevel(s_linear, i.uv, 0);
    if (g_blur.w > 0)
    {
        int n = (int)g_blur.w;
        float3 all = 0;
        [loop] for (int y = 0; y < n; y++)
            [loop] for (int x = 0; x < n; x++)
                all += t_sharp.SampleLevel(s_linear, i.uv + (float2(x, y) - (n - 1) * 0.5) * g_blur.xy, 0).rgb;
        return float4(all / (n * n), 1);
    }
    float3 sum = t_sharp.SampleLevel(s_linear, i.uv, 0).rgb;
    float weight = 1;
    [loop] for (int k = 1; k <= 40; k++)
    {
        float w = exp(-0.5 * k * k / max(g_blur.z * g_blur.z, 0.0001));
        if (w < 0.004)
            break;
        sum += w * (t_sharp.SampleLevel(s_linear, i.uv + g_blur.xy * k, 0).rgb + t_sharp.SampleLevel(s_linear, i.uv - g_blur.xy * k, 0).rgb);
        weight += 2 * w;
    }
    return float4(sum / weight, 1);
}
