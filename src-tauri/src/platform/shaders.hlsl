// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

cbuffer Draw : register(b0) {
    float4 rect;   // destination in pixels
    float4 clip_;  // rounded clip in pixels
    float4 p0;
    float4 p1;
    float4 p2;
    float4 p3;
    float2 canvas;
    float radius;
    float alpha;
};

Texture2D t0 : register(t0);
Texture2D t1 : register(t1);
SamplerState lin : register(s0);

struct V {
    float4 pos : SV_Position;
    float2 uv : TEXCOORD0;
};

V vs(uint id : SV_VertexID) {
    float2 c = float2(id & 1, id >> 1);
    float2 p = rect.xy + c * rect.zw;
    V o;
    o.pos = float4(p.x / canvas.x * 2 - 1, 1 - p.y / canvas.y * 2, 0, 1);
    o.uv = c;
    return o;
}

float box(float2 p, float4 r, float rad) {
    float2 h = r.zw * 0.5;
    float2 q = abs(p - r.xy - h) - h + rad;
    return length(max(q, 0)) + min(max(q.x, q.y), 0) - rad;
}

float cover(float2 p) {
    return saturate(0.5 - box(p, clip_, radius));
}

float noise(float2 p) {
    return frac(52.9829189 * frac(dot(p, float2(0.06711056, 0.00583715)))) - 0.5;
}

// Background: p0 and p1 are colours, p2.xy is the gradient direction.
float4 ps_gradient(V i) : SV_Target {
    float2 p = i.pos.xy - canvas * 0.5;
    float len = abs(p2.x) * canvas.x + abs(p2.y) * canvas.y;
    float t = saturate(dot(p, p2.xy) / len + 0.5);
    float3 c = lerp(p0.rgb, p1.rgb, t) + noise(i.pos.xy) / 255.0;
    return float4(c, 1);
}

// Background picture: p0 is the source window, p1.x is the blur in texels.
float4 ps_picture(V i) : SV_Target {
    float2 uv = p0.xy + i.uv * p0.zw;
    float2 size;
    t0.GetDimensions(size.x, size.y);
    float b = p1.x;
    if (b < 0.5) return float4(t0.Sample(lin, uv).rgb, 1);
    float lod = max(0, log2(b * 0.35));
    float3 sum = 0;
    float w = 0;
    [loop] for (int k = 0; k < 40; k++) {
        float r = sqrt((k + 0.5) / 40.0);
        float a = k * 2.3999632;
        float g = exp(-2.0 * r * r);
        sum += t0.SampleLevel(lin, uv + float2(cos(a), sin(a)) * r * b / size, lod).rgb * g;
        w += g;
    }
    return float4(sum / w + noise(i.pos.xy) / 255.0, 1);
}

// Soft shadow of the clip shape: p0.x is the blur, p0.y the offset.
float4 ps_shadow(V i) : SV_Target {
    float4 r = clip_;
    r.y += p0.y;
    float s = max(p0.x * 0.5, 0.5);
    float d = box(i.pos.xy, r, min(radius + s, min(r.z, r.w) * 0.5));
    float x = d / s;
    float a = 0.5 - 0.5 * x / sqrt(1 + x * x) * (1 - 0.0 * x);
    a = a * a * (3 - 2 * a);
    return float4(0, 0, 0, saturate(a * alpha + noise(i.pos.xy) / 255.0 * step(0.004, a)));
}

float3 rgb709(float y, float2 c) {
    y = (y - 16.0 / 255.0) * (255.0 / 219.0);
    c = (c - 128.0 / 255.0) * (255.0 / 224.0);
    return saturate(float3(y + 1.5748 * c.y, y - 0.187324 * c.x - 0.468124 * c.y, y + 1.8556 * c.x));
}

float3 soft(float2 uv) {
    // A take of another shape has black bars. p3.x says so.
    if (p3.x > 0.5 && (any(uv < 0) || any(uv > 1))) return float3(16.0 / 255.0, 0.5, 0.5);
    return float3(t0.SampleLevel(lin, uv, 0).r, t1.SampleLevel(lin, uv, 0).rg);
}

// Catmull-Rom luma in nine bilinear reads keeps enlarged text crisp.
float sharp(float2 uv, float2 size) {
    float2 p = uv * size;
    float2 c = floor(p - 0.5) + 0.5;
    float2 f = p - c;
    float2 w0 = f * (-0.5 + f * (1.0 - 0.5 * f));
    float2 w1 = 1.0 + f * f * (-2.5 + 1.5 * f);
    float2 w2 = f * (0.5 + f * (2.0 - 1.5 * f));
    float2 w3 = f * f * (-0.5 + 0.5 * f);
    float2 w12 = w1 + w2;
    float2 a = (c - 1) / size, b = (c + w2 / w12) / size, d = (c + 2) / size;
    float s = 0;
    s += t0.SampleLevel(lin, float2(a.x, a.y), 0).r * w0.x * w0.y;
    s += t0.SampleLevel(lin, float2(b.x, a.y), 0).r * w12.x * w0.y;
    s += t0.SampleLevel(lin, float2(d.x, a.y), 0).r * w3.x * w0.y;
    s += t0.SampleLevel(lin, float2(a.x, b.y), 0).r * w0.x * w12.y;
    s += t0.SampleLevel(lin, float2(b.x, b.y), 0).r * w12.x * w12.y;
    s += t0.SampleLevel(lin, float2(d.x, b.y), 0).r * w3.x * w12.y;
    s += t0.SampleLevel(lin, float2(a.x, d.y), 0).r * w0.x * w3.y;
    s += t0.SampleLevel(lin, float2(b.x, d.y), 0).r * w12.x * w3.y;
    s += t0.SampleLevel(lin, float2(d.x, d.y), 0).r * w3.x * w3.y;
    return s;
}

// Video: p0 and p1 are the camera windows, p2 = source size, motion steps, mirror.
float4 ps_video(V i) : SV_Target {
    float a = cover(i.pos.xy) * alpha;
    clip(a - 0.001);
    float2 q = i.uv;
    if (p2.w > 0.5) q.x = 1 - q.x;
    float2 size = p2.xy;
    float2 foot = p0.zw * size / rect.zw;
    int n = (int)p2.z;
    float3 yuv = 0;
    if (n > 1) {
        float j = noise(i.pos.xy);
        [loop] for (int k = 0; k < n; k++) {
            float4 v = lerp(p0, p1, (k + 0.5 + j) / n);
            yuv += soft(v.xy + q * v.zw);
        }
        yuv /= n;
    } else if (max(foot.x, foot.y) > 1.05) {
        int m = min(4, (int)ceil(max(foot.x, foot.y)));
        float2 st = p0.zw / rect.zw / m;
        float2 o = p0.xy + q * p0.zw - st * (m - 1) * 0.5;
        [loop] for (int y = 0; y < m; y++)
            [loop] for (int x = 0; x < m; x++)
                yuv += soft(o + float2(x, y) * st);
        yuv /= m * m;
    } else if (p3.x > 0.5) {
        yuv = soft(p0.xy + q * p0.zw);
    } else {
        float2 uv = p0.xy + q * p0.zw;
        yuv = float3(sharp(uv, size), t1.SampleLevel(lin, uv, 0).rg);
    }
    return float4(rgb709(yuv.x, yuv.yz) * a, a);
}

// A hidden place. p1 is where it is in the recording. The colour comes only from the edge around it,
// so nothing of what is underneath can be worked out from the result.
float4 ps_cover(V i) : SV_Target {
    float a = cover(i.pos.xy);
    clip(a - 0.001);
    float2 size;
    t0.GetDimensions(size.x, size.y);
    float2 out_ = 3.0 / size;
    float3 l = 0, r = 0;
    [loop] for (int k = 0; k < 12; k++) {
        float y = p1.y + p1.w * (k + 0.5) / 12.0;
        l += soft(saturate(float2(p1.x - out_.x, y)));
        r += soft(saturate(float2(p1.x + p1.z + out_.x, y)));
    }
    // At the edge of the recording there is only one side to look at, or none.
    bool hasL = p1.x - out_.x > 0, hasR = p1.x + p1.z + out_.x < 1;
    float3 none = float3(1.5, 6.0, 6.0);
    if (!hasL) l = hasR ? r : none;
    if (!hasR) r = hasL ? l : none;
    float3 c = rgb709(lerp(l.x, r.x, i.uv.x) / 12.0, lerp(l.yz, r.yz, i.uv.x) / 12.0);
    // A little darker or lighter than its surroundings, so viewers see that something was hidden on purpose.
    float lum = dot(c, float3(0.2126, 0.7152, 0.0722));
    c = lerp(c, lum > 0.5 ? 0.0 : 1.0, 0.09);
    return float4(c * a, a);
}

// Premultiplied picture kept inside the clip shape.
float4 ps_sprite(V i) : SV_Target {
    return t0.Sample(lin, i.uv) * alpha * cover(i.pos.xy);
}

// Click ring: p0 = centre, radius, line width. p1 = colour.
float4 ps_ring(V i) : SV_Target {
    float d = length(i.pos.xy - p0.xy);
    float disc = saturate(p0.z - d + 0.5);
    float ring = disc - saturate(p0.z - p0.w - d + 0.5);
    float a = (disc * 0.35 + ring * 0.65) * alpha * cover(i.pos.xy);
    return float4(p1.rgb * a, a);
}

// RGB to NV12 planes. p0 is the source window.
float3 src(V i) {
    float2 uv = p0.xy + i.uv * p0.zw;
    // A resized window is letterboxed in black.
    if (any(uv < 0) || any(uv > 1)) return 0;
    return t0.SampleLevel(lin, uv, 0).rgb;
}

float ps_y(V i) : SV_Target {
    return dot(src(i), float3(0.2126, 0.7152, 0.0722)) * (219.0 / 255.0) + 16.0 / 255.0;
}

float2 ps_uv(V i) : SV_Target {
    float3 c = src(i);
    float y = dot(c, float3(0.2126, 0.7152, 0.0722));
    return float2((c.b - y) / 1.8556, (c.r - y) / 1.5748) * (224.0 / 255.0) + 128.0 / 255.0;
}
