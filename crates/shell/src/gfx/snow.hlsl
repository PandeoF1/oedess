
// Snow: in the air, lying in heaps, rolled into balls, and what it takes to make somebody of them. Only compiled once it snows.
// Read after shader.hlsl, whose vertex shader it shares. All lengths are in pixels.

static const float SNOW_FLAKE = 11, SNOW_PILE = 12, SNOW_BALL = 13;

float speck(float2 p) { return frac(sin(dot(p, float2(127.1, 311.7))) * 43758.5453); }

// Smooth noise, 0..1, a bump per unit.
float grain(float2 p)
{
    float2 i = floor(p), f = frac(p);
    f = f * f * (3 - 2 * f);
    return lerp(lerp(speck(i), speck(i + float2(1, 0)), f.x), lerp(speck(i + float2(0, 1)), speck(i + 1), f.x), f.y);
}

// Snow is white in the light and blue in the shade. On a white window, the shade is what one sees of it.
float3 powder(float light) { return lerp(float3(0.50, 0.63, 0.86), float3(0.99, 1.0, 1.0), saturate(light)); }

// p: how soft its edge is, whether it is a crystal, how far it has turned.
float4 flake(Varying i)
{
    float2 r = i.rect.zw * 0.5;
    float2 at = (i.px - i.rect.xy - r) / r;
    float l = length(at);
    float ink;
    if (i.p.y > 0)
    {
        // One arm, seen six times. In widths of a pixel, so that it is never thinner than one.
        float turn = atan2(at.y, at.x) + i.p.z;
        turn = abs(frac(turn / 1.0472) - 0.5) * 1.0472;
        float2 arm = float2(cos(turn), sin(turn)) * l * r.x;
        float2 twig = arm - float2(0.52 * r.x, 0);
        float side = abs(dot(twig, float2(-0.866, 0.5)));
        float along = dot(twig, float2(0.5, 0.866));
        float thick = max(0.5, r.x * 0.075);
        ink = arm.x < r.x ? saturate(thick + 0.5 - arm.y) : 0;
        ink = max(ink, along > 0 && along < 0.34 * r.x ? saturate(thick + 0.4 - side) : 0);
        ink = max(ink, 0.30 * saturate(1 - l));
    }
    else
        ink = 1 - smoothstep(1 - i.p.x, 1, l);
    float3 c = lerp(i.c0.rgb, i.c0.rgb * float3(0.62, 0.74, 0.94), smoothstep(0.25, 1, l) * i.p.w);
    return premul(float4(c, i.c0.a), ink);
}

// One column of a heap, between two depths. p: these and how steep it is there; q: where it lies, and pixels per unit.
float4 pile(Varying i)
{
    float2 at = i.px - i.rect.xy;
    if (at.x < 0 || at.x >= i.rect.z)
        return 0;
    float t = at.x / i.rect.z, u = 1 - t, k = i.q.y;
    float h = u * u * (1 + 2 * t) * i.p.x + t * t * (1 + 2 * u) * i.p.y + t * u * (u * i.p.z - t * i.p.w);
    float steep = (6 * t * u * (i.p.y - i.p.x) + u * (1 - 3 * t) * i.p.z + t * (3 * t - 2) * i.p.w) / i.rect.z;
    float x = (i.px.x + i.q.z) / k;
    h += (grain(float2(x * 0.45, 7)) - 0.5) * min(h * 0.25, 1.6 * k);
    float below = i.px.y - (i.q.x - h);
    float cover = saturate(below / sqrt(1 + steep * steep) + 0.5) * saturate(h);
    // It hangs over the edge a little, here more than there, and its shadow falls below.
    float lip = min(h * 0.24, 4.5 * k) * (0.55 + 0.45 * sin(x * 0.13 + 2.4 * sin(x * 0.041)));
    float under = i.px.y - i.q.x - lip;
    float deep = max(below, 0) / k;
    float light = 0.96 - 0.42 * smoothstep(0, 46, deep) - 0.30 * smoothstep(-5 * k, 0, under);
    // Lit from the left: a slope that rises to the right is in the light.
    light += clamp(-steep, -1, 1) * 0.16 * exp(-deep / 9);
    light += (grain(float2(x, i.px.y / k) * 0.35) - 0.5) * 0.10 + 0.20 * exp(-deep * 0.9);
    float3 c = powder(light);
    c += step(0.992, speck(floor(float2(x, i.px.y / k) * 0.8))) * 0.25 * exp(-deep / 12);
    float shadow = 0.26 * saturate(h / (6 * k)) * saturate(1 - under / (5 * k)) * step(0, under);
    float ink = cover * saturate(0.5 - under);
    return premul(float4(saturate(c), 1), ink) + float4(0, 0, 0, shadow * (1 - ink) * cover);
}

// p: how far it has turned, which one it is, pixels per unit.
float4 ball(Varying i)
{
    float r = i.rect.z * 0.5;
    float2 at = (i.px - i.rect.xy - r) / r;
    float l = length(at);
    float cover = saturate((1 - l) * r + 0.5);
    if (cover <= 0)
        return 0;
    float z = sqrt(saturate(1 - l * l));
    float s, c;
    sincos(-i.p.x, s, c);
    float2 skin = float2(c * at.x - s * at.y, s * at.x + c * at.y) * (1.35 - 0.35 * z) * r / i.p.z + i.p.y * 17.3;
    float bumps = grain(skin * 0.13) * 0.6 + grain(skin * 0.34) * 0.4 - 0.5;
    float light = dot(float3(at, z), normalize(float3(-0.45, -0.72, 0.62)));
    light = 0.66 + 0.40 * light + bumps * 0.24 * (0.4 + z);
    // The snow around throws some light back from below.
    light += 0.16 * smoothstep(0.2, 1, at.y) * z;
    light -= 0.34 * smoothstep(0.80, 1, l) * (0.55 + 0.45 * dot(at, float2(0.5, 0.8)));
    float3 ink = powder(light) + step(0.988, speck(floor(skin * 0.75))) * 0.22 * z;
    return premul(float4(saturate(ink), 1), cover);
}

// Anything long: from a point to another, thick at one end and thin at the other, in two colours. p: both points; q: both widths,
// and whether its ends are cut straight.
float4 bone(Varying i)
{
    float2 a = i.px - i.p.xy, b = i.p.zw - i.p.xy;
    float len = max(length(b), 0.001);
    float2 dir = len > 0.01 ? b / len : float2(1, 0);
    float along = dot(a, dir), t = saturate(along / len);
    float across = dot(a, float2(-dir.y, dir.x));
    float thick = lerp(i.q.x, i.q.y, t);
    float d = i.q.z > 0 ? max(abs(across) - thick, max(-along, along - len)) : length(a - b * t) - thick;
    // Round, and lit from above.
    float up = across / max(thick, 0.5) * (dir.x < 0 ? 1 : -1);
    float4 c = lerp(i.c0, i.c1, t);
    c.rgb = saturate(c.rgb * (1 + 0.24 * clamp(up, -1, 1)));
    return premul(c, saturate(0.5 - d));
}

float4 ps_snow(Varying i) : SV_Target
{
    float kind = i.q.w;
    if (kind == SNOW_FLAKE)
        return flake(i);
    if (kind == SNOW_PILE)
        return pile(i);
    if (kind == SNOW_BALL)
        return ball(i);
    return bone(i);
}
