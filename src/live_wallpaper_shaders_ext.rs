//! Cinema-Grade Ultra-Detailed HLSL Shaders — Group A (Themes 1–14) & Router for Group B (15–27).

use crate::config::LiveWallpaperTheme;

/// Returns `(hlsl_source, needs_sim_b, warmup_steps, substeps_per_frame)` for all 27 extended themes.
pub fn ext_theme_shader_spec(
    theme: LiveWallpaperTheme,
) -> Option<(&'static str, bool, u32, u32)> {
    match theme {
        LiveWallpaperTheme::PaperTheaterLighthouse => Some((HLSL_PAPER_LIGHTHOUSE, false, 6, 1)),
        LiveWallpaperTheme::InteractivePeriodicTable => Some((HLSL_PERIODIC_TABLE, false, 4, 1)),
        LiveWallpaperTheme::VelvetFluidInk => Some((HLSL_VELVET_FLUID_INK, true, 30, 2)),
        LiveWallpaperTheme::OrigamiFacetMesh => Some((HLSL_ORIGAMI_FACETS, false, 8, 1)),
        LiveWallpaperTheme::TopographicElevation => Some((HLSL_TOPOGRAPHIC_MAP, false, 6, 1)),
        LiveWallpaperTheme::ChiseledBasRelief => Some((HLSL_CHISELED_RELIEF, false, 4, 1)),
        LiveWallpaperTheme::KyotoLanternShadowbox => Some((HLSL_KYOTO_SHADOWBOX, false, 6, 1)),
        LiveWallpaperTheme::AbyssalJellyfishRays => Some((HLSL_ABYSSAL_JELLYFISH, false, 6, 1)),
        LiveWallpaperTheme::CosmicNebulaStarfield => Some((HLSL_COSMIC_NEBULA, false, 6, 1)),
        LiveWallpaperTheme::BokehCityOverlook => Some((HLSL_BOKEH_OVERLOOK, false, 8, 1)),
        LiveWallpaperTheme::ConstellationStarAtlas => Some((HLSL_CONSTELLATION_ATLAS, false, 4, 1)),
        LiveWallpaperTheme::SkeletonHorologyCalibre => Some((HLSL_SKELETON_HOROLOGY, false, 4, 1)),
        LiveWallpaperTheme::SunsetSeaTrain => Some((HLSL_SUNSET_SEA_TRAIN, false, 10, 1)),
        LiveWallpaperTheme::StorybookTreehouse => Some((HLSL_STORYBOOK_TREEHOUSE, false, 6, 1)),
        LiveWallpaperTheme::ObservableUniverse3D => {
            Some((crate::live_wallpaper_cosmos::HLSL_OBSERVABLE_UNIVERSE_3D, false, 4, 1))
        }
        other => crate::live_wallpaper_shaders_ext2::ext2_theme_shader_spec(other),
    }
}

// ============================================================================
// 1. AURORA CLIFFSIDE BEACON (100% Original 4K Nordic Basalt Cliff, Aurora & Fresnel Beam)
// ============================================================================
const HLSL_PAPER_LIGHTHOUSE: &str = r#"
float4 PSSimA(PSIn inp) : SV_TARGET {
    float2 uv = inp.uv;
    float dt = uResTime.w;
    if (uExtra.x < 1.5) return float4(0.0, 0.0, 0.0, 0.0);
    float4 prev = tSimA.Sample(sClamp, uv);
    float aspect = uResTime.x / max(uResTime.y, 1.0);
    float2 sway = prev.xy * exp(-dt * 2.4);
    if (uExtra.y > 0.5 && uMouseVel.z > 0.15) {
        float d = length((uv - uMouse.xy) * float2(aspect, 1.0));
        sway += clamp(uMouseVel.xy, -2.5, 2.5) * exp(-d * d * 18.0) * dt * 2.2;
    }
    return float4(clamp(sway, -1.0, 1.0), 0.0, 0.0);
}

float4 PSDisplay(PSIn inp) : SV_TARGET {
    float2 uv = inp.uv;
    float aspect = uResTime.x / max(uResTime.y, 1.0);
    float t = uResTime.z * max(uSimRes.z, 0.25);
    bool isAmber = (uSimRes.w > 0.5);

    float2 baseUv = sceneCoverUv(uv, 0.96);
    float2 artDx = ddx(baseUv);
    float2 artDy = ddy(baseUv);
    float depth = sampleSmoothMask(baseUv).r;

    float2 cam = (uExtra.y > 0.5)
        ? (clamp(uPan.zw - 0.5, -0.5, 0.5) * 0.016)
        : float2(sin(t * 0.24) * 0.005, cos(t * 0.19) * 0.0025);
    float2 parUv = baseUv - cam * (depth - 0.36);

    float4 mask = tSceneMask.SampleLevel(sClamp, saturate(parUv), 0.0);
    float2 sim = tSimA.Sample(sClamp, uv).xy;

    float2 sampleUv = clamp(parUv, float2(0.002, 0.002), float2(0.998, 0.998));
    float3 col = pow(max(tSceneArt.SampleGrad(sClamp, sampleUv, artDx, artDy).rgb, 0.0), 2.2);

    // Evaluates aurora curtain radiance for both sky AND wave reflections (zero rectangular holes!)
    float ax = baseUv.x * 4.8 + sin(baseUv.y * 3.8 + t * 0.22) * 0.52;
    float nA = fbm(float2(ax, t * 0.14));
    float rays = pow(0.5 + 0.5 * sin(ax * 6.2 + nA * 5.2 - t * 0.55), 2.8);
    float band1 = exp(-pow((baseUv.y - 0.21 - sin(baseUv.x * 3.6 + t * 0.24) * 0.065) * 7.2, 2.0));
    float band2 = exp(-pow((baseUv.y - 0.34 + cos(baseUv.x * 4.4 - t * 0.19) * 0.055) * 8.2, 2.0));
    float3 aurPrimary = isAmber ? float3(1.0, 0.54, 0.18) : float3(0.08, 0.96, 0.64);
    float3 aurTop     = isAmber ? float3(0.90, 0.24, 0.45) : float3(0.42, 0.22, 0.96);
    float3 aurSky = (aurPrimary * band1 + aurTop * band2 * 0.70) * (0.42 + 0.78 * rays) * (1.0 + uAudio.y * 0.42);
    col += aurSky * mask.b * 0.64;

    // 4K/8K Perspective Animated Arctic Ocean Waves (`mask.a > 0.02`, reflecting aurora, sky & lighthouse beam!)
    float horizon = 0.668;
    if (parUv.y > horizon && mask.a > 0.04) {
        float wy = max(parUv.y - horizon, 0.003);
        float zP = 0.14 / wy;
        float wx = (parUv.x - 0.5) * aspect * zP;
        float w1 = sin(wx * 4.2 + zP * 5.6 - t * 1.9);
        float w2 = cos(wx * 7.8 - zP * 9.2 - t * 2.5 + 1.1);
        float w3 = fbm(float2(wx * 2.2 - t * 0.35, zP * 3.0 + t * 0.25)) - 0.5;
        float2 nWave = float2(w1 * 0.014 + w3 * 0.022 + sim.x * 0.015, w2 * 0.018 + sim.y * 0.015);

        float2 refUv = clamp(float2(parUv.x + nWave.x, horizon - wy * 0.84 + nWave.y), float2(0.004, 0.004), float2(0.996, horizon - 0.004));
        float3 refSky = pow(max(tSceneArt.SampleGrad(sClamp, refUv, artDx, artDy).rgb, 0.0), 2.2);
        float aurRef = (0.45 + 0.55 * sin(refUv.x * 4.8 * 6.2 - t * 0.55 + nA * 4.0)) * exp(-wy * 4.2);
        float3 seaBase = lerp(float3(0.008, 0.022, 0.045), refSky + aurPrimary * aurRef * 0.38, 0.34 + 0.56 * pow(saturate(1.0 - wy * 2.2), 2.2));
        // Moonlit & aurora crest specular facets across icy swells
        float facet = pow(saturate(0.52 + 0.48 * (w1 * 0.55 + w2 * 0.45)), 5.0);
        seaBase += lerp(float3(0.18, 0.44, 0.62), aurPrimary, 0.42) * facet * 0.16;
        // Soft coastal surf foam along cliff waterline
        float cliffEdge = smoothstep(0.06, 0.48, mask.a) * (1.0 - smoothstep(0.48, 0.85, mask.a));
        seaBase = lerp(seaBase, float3(0.72, 0.88, 0.92), saturate(cliffEdge * 0.18 * (0.5 + 0.5 * w1)));
        col = lerp(col, seaBase, smoothstep(0.04, 0.24, mask.a));
    }

    // Dual-lobe rotating Fresnel prism beam locked precisely to tower crystal lantern `(0.245, 0.295)`!
    float2 lantern = float2(0.245, 0.295) + cam * 0.32;
    float2 dL = (baseUv - lantern) * float2(aspect, 1.0);
    float distL = length(dL);
    float angL = atan2(dL.y, dL.x);
    float mainAim = 0.06 + sin(t * 0.58) * 0.32;
    float ang1 = abs(atan2(sin(angL - mainAim), cos(angL - mainAim)));
    float ang2 = abs(atan2(sin(angL - (mainAim + PI)), cos(angL - (mainAim + PI))));
    float cone1 = exp(-ang1 * ang1 * 24.0) * 0.85 + exp(-ang1 * ang1 * 5.6) * 0.22;
    float cone2 = exp(-ang2 * ang2 * 28.0) * 0.34;
    float beam = (cone1 + cone2) * exp(-distL * 1.10) * smoothstep(0.012, 0.075, distL) * (1.0 - mask.a * 0.52);
    float coreGlow = exp(-distL * distL * 145.0);
    float pulse = 0.92 + 0.08 * sin(t * 2.6) + uAudio.x * 0.42 + uMouseVel.w * 0.30;

    float3 beaconHue = isAmber ? float3(1.0, 0.72, 0.30) : float3(0.95, 0.84, 0.54);
    col += beaconHue * (beam * 0.44 + coreGlow * 0.72 + mask.g * 0.16) * pulse;
    // Shimmering beacon beam reflection onto right fjord sea
    if (parUv.y > horizon && mask.a > 0.10) {
        float beamSea = exp(-pow(parUv.x - (0.58 + sin(t * 0.58) * 0.18), 2.0) * 14.0) * exp(-(parUv.y - horizon) * 6.5);
        col += beaconHue * beamSea * 0.14 * (0.5 + 0.5 * sin(parUv.x * 48.0 - t * 2.2));
    }

    // Fine sea-spray & atmospheric mist motes catching the Fresnel beam
    float2 mp = uv * float2(aspect, 1.0) * 14.0 + float2(-t * 0.14, -t * 0.05);
    float2 cid = floor(mp);
    float h = hash12(cid + 13.7);
    if (h > 0.80) {
        float d = length(frac(mp) - 0.5 - (hash22(cid + 5.1) - 0.5) * 0.62);
        float mote = exp(-d * d * 320.0) * (0.45 + 0.55 * sin(t * 2.4 + h * 19.0));
        col += float3(1.0, 0.96, 0.86) * mote * (0.06 + beam * 0.72);
    }

    for (int r = 0; r < 8; r++) {
        float age = uResTime.z - uRipples[r].z;
        if (age > 0.0 && age < 2.2 && uRipples[r].w > 0.01) {
            float d = length((uv - uRipples[r].xy) * float2(aspect, 1.0));
            col += beaconHue * exp(-pow((d - age * 0.34) * 26.0, 2.0)) * exp(-age * 2.2) * 0.10 * uRipples[r].w;
        }
    }

    float2 vc = (uv - 0.5) * float2(1.04, 1.08);
    col *= saturate(1.0 - 0.18 * dot(vc, vc));
    return float4(finalizeArtColor(col, inp.pos.xy), 1.0);
}
"#;

// ============================================================================
// 2. QUANTUM PERIODIC LAB (4K Glass Bento Capsules + Split Quantum Chamber Modal!)
// ============================================================================
const HLSL_PERIODIC_TABLE: &str = r#"
float4 PSSimA(PSIn inp) : SV_TARGET { return float4(0.0, 0.0, 0.0, 0.0); }

float4 PSDisplay(PSIn inp) : SV_TARGET {
    float2 uv = inp.uv;
    float aspect = uResTime.x / max(uResTime.y, 1.0);
    float t = uResTime.z * max(uSimRes.z, 0.25);
    bool isCryo = (uSimRes.w > 0.5);

    float3 art = pow(max(tSceneArt.Sample(sClamp, uv).rgb, 0.0), 2.2);
    // Point-exact cell ID lookup so element & category borders never bleed!
    int3 mCoord = int3((int)(saturate(uv.x) * 959.0), (int)(saturate(uv.y) * 539.0), 0);
    float4 mask = tSceneMask.Load(mCoord);

    if (isCryo) {
        float lum = dot(art, float3(0.299, 0.587, 0.114));
        art = lerp(art, float3(0.010, 0.024, 0.046) + float3(0.32, 0.84, 1.0) * lum * 1.35, 0.58);
    }

    // Crisp hovered Bento capsule highlight
    float hoverBoost = 0.0;
    if (uExtra.y > 0.5 && uMouseVel.z > 0.12 && uInteract.w < 0.25) {
        int3 hmCoord = int3((int)(saturate(uMouse.x) * 959.0), (int)(saturate(uMouse.y) * 539.0), 0);
        float4 hm = tSceneMask.Load(hmCoord);
        if (hm.r > 0.002 && mask.r > 0.002 && abs(mask.r - hm.r) < 0.0015) {
            hoverBoost = 1.0;
        }
    }
    art *= (1.0 + hoverBoost * 0.65);
    art += float3(0.06, 0.10, 0.16) * hoverBoost;

    if (mask.r > 0.002) {
        float wave = 0.5 + 0.5 * sin(mask.b * 12.0 - t * 2.2);
        art *= (1.0 + uAudio.w * 0.30 * wave);
    }

    if (uInteract.z < -0.5 && mask.r > 0.002) {
        float targetG = (-uInteract.z) * (16.0 / 255.0);
        float matchCat = (abs(mask.g - targetG) < 0.02) ? 1.0 : 0.0;
        art *= lerp(0.15, 1.36, matchCat);
    }

    float focusMix = saturate(uInteract.w);
    for (int r = 0; r < 8; r++) {
        float age = uResTime.z - uRipples[r].z;
        if (age > 0.0 && age < 1.8 && uRipples[r].w > 0.01) {
            float d = length((uv - uRipples[r].xy) * float2(aspect, 1.0));
            art += float3(0.28, 0.58, 0.92) * exp(-pow((d - age * 0.44) * 34.0, 2.0)) * exp(-age * 2.0) * 0.20 * uRipples[r].w * (1.0 - focusMix * 0.90);
        }
    }

    // Widescreen Split Quantum Inspector Modal (`1320x800`, aspect 1.65:1 — ZERO text/ring collision & ZERO orange box halo!)
    if (focusMix > 0.004) {
        art *= lerp(1.0, 0.22, focusMix);

        float2 center = uInteract.xy;
        float halfH = lerp(0.06, 0.265, focusMix);
        float halfW = halfH * 1.65 / max(aspect, 0.5);
        float2 local = (uv - center) / float2(halfW, halfH);
        float2 cardUv = local * 0.5 + 0.5;

        // Clean rounded dark ambient drop shadow ONLY (no muddy colored box glow!)
        float2 qBox = abs(local) - float2(0.92, 0.90);
        float roundD = max(length(max(qBox, 0.0)) - 0.06, 0.0);
        art *= (1.0 - exp(-roundD * roundD * 22.0) * focusMix * 0.72);

        if (cardUv.x >= 0.0 && cardUv.x <= 1.0 && cardUv.y >= 0.0 && cardUv.y <= 1.0) {
            float4 ov = tOverlay.Sample(sClamp, cardUv);
            float3 cardLin = pow(max(ov.rgb, 0.0), 2.2);

            // Live Orbiting Quantum Bohr Shells with EXACT IUPAC electron counts per element (all 1..=7 shells)!
            float2 chVec = (cardUv - float2(0.245, 0.52)) * float2(1.65, 1.0);
            float br = length(chVec);
            float inChamber = smoothstep(0.355, 0.335, br);
            if (inChamber > 0.002 && ov.a > 0.5) {
                float bang = atan2(chVec.y, chVec.x);
                float bohrAccum = 0.0;
                float dotAccum = 0.0;
                float sCnt[7] = {
                    uShells0.x, uShells0.y, uShells0.z, uShells0.w,
                    uShells1.x, uShells1.y, uShells1.z
                };
                int numShells = (int)clamp(round(uShells1.w), 1.0, 7.0);
                float maxR = (numShells == 1) ? 0.165 : ((numShells <= 3) ? 0.255 : 0.312);
                float minR = (numShells >= 6) ? 0.056 : 0.072;
                float stepR = (maxR - minR) / max((float)(numShells - 1), 1.0);
                for (int si = 0; si < 7; si++) {
                    if (si < numShells) {
                        float sr = (numShells == 1) ? 0.155 : (minR + (float)si * stepR);
                        float ringWidth = (numShells >= 6) ? 260.0 : 210.0;
                        float ring = exp(-pow((br - sr) * ringWidth, 2.0));
                        bohrAccum += ring * 0.36;
                        float dir = ((si & 1) == 0) ? 1.0 : -1.0;
                        float spd = (1.05 - (float)si * 0.11) * dir;
                        float nDots = max(round(sCnt[si]), 1.0);
                        float phaseNorm = frac((bang + t * spd + (float)si * 0.75) / (2.0 * PI));
                        float aFrac = frac(phaseNorm * nDots);
                        float aMod = aFrac - 0.5;
                        float arcD = abs(aMod) * (2.0 * PI * sr / nDots);
                        float ed = length(float2(br - sr, arcD));
                        // Scale bead & halo tightness on dense 18/32-electron outer shells so all electrons resolve clearly!
                        float denseK = clamp(nDots / 12.0, 1.0, 2.6);
                        float trail = smoothstep(0.45, 0.14, aFrac) * ring * (0.24 / sqrt(denseK));
                        dotAccum += exp(-ed * ed * (11000.0 * denseK)) * 1.15
                                  + exp(-ed * ed * (1900.0 * denseK)) * 0.24
                                  + trail;
                    }
                }
                float3 accentSample = pow(max(tOverlay.Sample(sClamp, float2(0.50, 0.026)).rgb, 0.08), 2.2);
                float3 bohrTint = lerp(accentSample, float3(0.75, 0.90, 1.0), 0.35);
                cardLin += bohrTint * (bohrAccum + dotAccum * (1.0 + uAudio.x * 0.5)) * inChamber;
            }

            art = lerp(art, cardLin, ov.a * focusMix);
        }
    }

    return float4(finalizeArtColor(art, inp.pos.xy), 1.0);
}
"#;

// ============================================================================
// 3. VELVET FLUID INK (Hyper-Crisp Marbled Liquid-Silk Curl Filaments + Specular Ink Ridges!)
// ============================================================================
const HLSL_VELVET_FLUID_INK: &str = r#"
float2 curlField(float2 p, float t) {
    float e = 0.015;
    float a = fbm(p + float2(t * 0.055, -t * 0.042));
    float ax = fbm(p + float2(e, 0.0) + float2(t * 0.055, -t * 0.042));
    float ay = fbm(p + float2(0.0, e) + float2(t * 0.055, -t * 0.042));
    return clamp(float2((ay - a) / e, -(ax - a) / e), -3.0, 3.0);
}

// Pass A: Persistent vortex & swipe displacement field
float4 PSSimA(PSIn inp) : SV_TARGET {
    float2 uv = inp.uv;
    float2 px = 1.0 / uSimRes.xy;
    float aspect = uResTime.x / max(uResTime.y, 1.0);
    float t = uResTime.z * max(uSimRes.z, 0.25);
    float dt = min(uResTime.w, 0.025);
    if (uExtra.x < 1.5) return float4(0.0, 0.0, 0.0, 0.0);

    float2 cf = curlField(uv * float2(aspect, 1.0) * 2.2, t) * 0.08;
    float4 prev = tSimA.Sample(sWrap, uv - (cf + tSimA.Sample(sWrap, uv).xy * 0.22) * dt);
    float2 vL = tSimA.Sample(sWrap, uv - float2(px.x, 0.0)).xy;
    float2 vR = tSimA.Sample(sWrap, uv + float2(px.x, 0.0)).xy;
    float2 vU = tSimA.Sample(sWrap, uv - float2(0.0, px.y)).xy;
    float2 vD = tSimA.Sample(sWrap, uv + float2(0.0, px.y)).xy;
    float2 vel = lerp(prev.xy, 0.25 * (vL + vR + vU + vD), 0.08) * exp(-dt * 0.95);

    if (uExtra.y > 0.5 && uMouseVel.z > 0.12) {
        float dm = distToSeg(uv, uMouse.zw, uMouse.xy, aspect);
        float2 mv = clamp(uMouseVel.xy, -1.6, 1.6);
        vel += (mv * 0.8 + float2(-mv.y, mv.x) * 0.45) * exp(-dm * dm * 165.0) * dt * 2.6;
    }
    for (int r = 0; r < 8; r++) {
        float age = uResTime.z - uRipples[r].z;
        if (age > 0.0 && age < 0.25 && uRipples[r].w > 0.01) {
            float2 dir = uv - uRipples[r].xy;
            float d = length(dir * float2(aspect, 1.0));
            float2 n = dir / max(length(dir), 0.02);
            vel += (n * 0.35 + float2(-n.y, n.x) * 0.95) * exp(-d * d * 55.0) * dt * 2.5 * uRipples[r].w;
        }
    }
    vel = clamp(vel, -0.85, 0.85);
    return float4(vel, clamp((vR.y - vL.y) - (vD.x - vU.x), -2.0, 2.0), saturate(length(vel)));
}

// Pass B: Slow pigment presence map (tracks where plum, olive-gold & emerald plumes concentrate)
float4 PSSimB(PSIn inp) : SV_TARGET {
    float2 uv = inp.uv;
    float aspect = uResTime.x / max(uResTime.y, 1.0);
    float t = uResTime.z * max(uSimRes.z, 0.25);
    float dt = min(uResTime.w, 0.025);
    if (uExtra.x < 1.5) {
        float2 p = uv * float2(aspect, 1.0);
        float a = exp(-dot(p - float2(0.24 * aspect, 0.64), p - float2(0.24 * aspect, 0.64)) * 7.5);
        float b = exp(-dot(p - float2(0.64 * aspect, 0.34), p - float2(0.64 * aspect, 0.34)) * 8.5);
        float c = exp(-dot(p - float2(0.86 * aspect, 0.26), p - float2(0.86 * aspect, 0.26)) * 6.5);
        return float4(a, b, c, 0.0);
    }
    float2 vel = curlField(uv * float2(aspect, 1.0) * 2.0, t) * 0.065 + tSimA.Sample(sWrap, uv).xy * 0.26;
    float4 prev = tSimB.Sample(sWrap, uv - vel * dt) * exp(-dt * 0.20);

    float2 j1 = float2(0.23 + 0.08 * sin(t * 0.26), 0.66 + 0.08 * cos(t * 0.21));
    float2 j2 = float2(0.65 + 0.09 * cos(t * 0.23), 0.32 + 0.08 * sin(t * 0.29));
    float2 j3 = float2(0.86 + 0.06 * sin(t * 0.18), 0.24 + 0.07 * cos(t * 0.24));
    prev.r += exp(-pow(length((uv - j1) * float2(aspect, 1.0)), 2.0) * 32.0) * dt * (0.48 + uAudio.x * 0.55);
    prev.g += exp(-pow(length((uv - j2) * float2(aspect, 1.0)), 2.0) * 36.0) * dt * (0.48 + uAudio.y * 0.55);
    prev.b += exp(-pow(length((uv - j3) * float2(aspect, 1.0)), 2.0) * 28.0) * dt * 0.42;

    if (uExtra.y > 0.5 && uMouseVel.z > 0.12) {
        float spd = length(uMouseVel.xy);
        if (spd > 0.03) {
            float dm = distToSeg(uv, uMouse.zw, uMouse.xy, aspect);
            float brush = exp(-dm * dm * 210.0) * clamp(spd, 0.0, 1.0) * dt * 1.1;
            prev.r += brush * (0.5 + 0.5 * sin(t * 0.8));
            prev.g += brush * (0.5 + 0.5 * cos(t * 0.8));
        }
    }
    return saturate(prev);
}

// 4-octave iterative domain-folded liquid marbling function (crisp Screenshot #3 velvet spirals!)
float3 evalVelvetSilk(float2 uv, float aspect, float t, float2 simVel, float4 weights, bool isCyanCrim) {
    float2 q = uv * float2(aspect, 1.0) * 2.35 - simVel * 0.42;
    float2 warp = q;
    float ridgeSum = 0.0;
    float amp = 1.0;
    for (int k = 0; k < 4; k++) {
        float fk = (float)k;
        float2 c = curlField(warp * (1.0 + fk * 0.55) + float2(fk * 3.1, -fk * 2.3), t * (0.7 + fk * 0.2));
        warp += c * (0.24 / (1.0 + fk * 0.65));
        float f = fbm(warp * (1.8 + fk * 0.85));
        float fold = 1.0 - abs(f * 2.0 - 1.0);
        ridgeSum += pow(fold, 2.8) * amp;
        amp *= 0.55;
    }
    float h = saturate(ridgeSum * 0.56);
    float sharpBand = sin(h * 14.0 + fbm(warp * 4.5) * 3.2) * 0.5 + 0.5;
    float obsidianCut = smoothstep(0.26, 0.78, h);

    // Rich dark-velvet pigment palette matching Screenshot #3 (deep plum, olive-chartreuse, pine moss, slate teal!)
    float3 cPlum = isCyanCrim ? float3(0.58, 0.04, 0.18) : float3(0.46, 0.03, 0.30);
    float3 cGold = isCyanCrim ? float3(0.06, 0.44, 0.58) : float3(0.44, 0.48, 0.10);
    float3 cMoss = isCyanCrim ? float3(0.22, 0.10, 0.44) : float3(0.03, 0.20, 0.11);
    float3 cRim  = isCyanCrim ? float3(0.55, 0.88, 1.0)  : float3(0.72, 0.78, 0.42);

    float wSum = max(weights.r + weights.g + weights.b, 0.001);
    float3 ink = (cPlum * weights.r + cGold * weights.g + cMoss * weights.b) / max(wSum, 0.65);
    float presence = smoothstep(0.14, 0.66, wSum) * obsidianCut;

    // Fine internal marbled striations + glowing silk-edge contour curls
    float3 col = ink * presence * (0.34 + 0.88 * sharpBand);
    col += lerp(ink * 1.4, cRim, 0.35) * pow(sharpBand, 5.0) * presence * (0.48 + uAudio.z * 0.45);
    return col;
}

float4 PSDisplay(PSIn inp) : SV_TARGET {
    float2 uv = inp.uv;
    float aspect = uResTime.x / max(uResTime.y, 1.0);
    float t = uResTime.z * max(uSimRes.z, 0.25);
    bool isCyanCrim = (uSimRes.w > 0.5);

    float2 simVel = tSimA.Sample(sWrap, uv).xy;
    float4 wC = tSimB.Sample(sWrap, uv);
    float3 cC = evalVelvetSilk(uv, aspect, t, simVel, wC, isCyanCrim);

    // Analytic screen-space height derivatives (`ddx`/`ddy`) for crisp 3D glossy wet-ink micro-normals!
    float hC = dot(cC, float3(0.3, 0.59, 0.11));
    float3 N = normalize(float3(-ddx(hC) * 32.0, -ddy(hC) * 32.0, 1.0));
    float3 L = normalize(float3(uMouse.x - 0.5, uMouse.y - 0.5, 0.72));
    float spec = pow(saturate(dot(N, normalize(L + float3(0.0, 0.0, 1.0)))), 42.0);
    float diff = 0.68 + 0.42 * saturate(dot(N, L));

    float3 col = float3(0.0006, 0.0006, 0.0010) + cC * diff + cC * spec * 0.62;
    float2 vc = (uv - 0.5) * float2(1.04, 1.08);
    col *= saturate(1.0 - 0.22 * dot(vc, vc));
    return float4(finalizeColor(col, inp.pos.xy), 1.0);
}
"#;

// ============================================================================
// 4. ORIGAMI 3D FACETS (True 3D Displaced Mountain-Valley Vertices + Washi/Anodized Micro-Grain)
// ============================================================================
const HLSL_ORIGAMI_FACETS: &str = r#"
float4 PSSimA(PSIn inp) : SV_TARGET {
    float2 uv = inp.uv;
    float2 px = 1.0 / uSimRes.xy;
    float aspect = uResTime.x / max(uResTime.y, 1.0);
    float dt = uResTime.w;
    if (uExtra.x < 1.5) return float4(0.0, 0.0, 0.0, 0.0);
    float4 cur = tSimA.Sample(sClamp, uv);
    float hL = tSimA.Sample(sClamp, uv - float2(px.x, 0.0)).x;
    float hR = tSimA.Sample(sClamp, uv + float2(px.x, 0.0)).x;
    float hU = tSimA.Sample(sClamp, uv - float2(0.0, px.y)).x;
    float hD = tSimA.Sample(sClamp, uv + float2(0.0, px.y)).x;
    float hNext = (2.0 * cur.x - cur.y + 0.21 * ((hL + hR + hU + hD) - 4.0 * cur.x)) * 0.968;
    if (uExtra.y > 0.5 && uMouseVel.z > 0.12) {
        float d = distToSeg(uv, uMouse.zw, uMouse.xy, aspect);
        hNext += exp(-d * d * 95.0) * clamp(length(uMouseVel.xy) + 0.18, 0.18, 1.5) * dt * 2.5;
    }
    for (int r = 0; r < 8; r++) {
        float age = uResTime.z - uRipples[r].z;
        if (age > 0.0 && age < 0.25 && uRipples[r].w > 0.01) {
            float d = length((uv - uRipples[r].xy) * float2(aspect, 1.0));
            hNext += exp(-d * d * 75.0) * dt * 4.8 * uRipples[r].w;
        }
    }
    return float4(clamp(hNext, -1.0, 1.0), cur.x, 0.0, 0.0);
}

float origamiVertexZ(float2 idx, float aspect, float t) {
    float2 vUv = float2(idx.x + idx.y * 0.5, idx.y * 0.866025) / (float2(aspect, 1.0) * 7.5);
    float simH = tSimA.SampleLevel(sClamp, saturate(vUv), 0).x;
    float checker = ((fmod(abs(idx.x + idx.y), 2.0) < 0.5) ? 1.0 : -1.0) * 0.34;
    float wave = sin(idx.x * 0.65 + idx.y * 0.45 + t * 0.95) * 0.26 + cos(idx.x * 0.35 - idx.y * 0.72 - t * 0.65) * 0.18;
    float2 dm = (vUv - uMouse.xy) * float2(aspect, 1.0);
    float mLift = exp(-dot(dm, dm) * 8.0) * 0.65 * uMouseVel.z * uExtra.y;
    return checker + wave + simH * 0.95 + mLift + uAudio.x * 0.28 * sin(idx.x + idx.y);
}

float4 PSDisplay(PSIn inp) : SV_TARGET {
    float2 uv = inp.uv;
    float aspect = uResTime.x / max(uResTime.y, 1.0);
    float t = uResTime.z * max(uSimRes.z, 0.25);
    bool isObsGold = (uSimRes.w > 0.5);

    float2 p = uv * float2(aspect, 1.0) * 7.5;
    float2 skew = float2(p.x - p.y * 0.57735, p.y * 1.1547);
    float2 cell = floor(skew);
    float2 f = frac(skew);
    bool upper = (f.x + f.y > 1.0);

    // Exact 3D triangle vertices with true displaced origami mountain-valley heights!
    float2 i0 = upper ? (cell + float2(1.0, 1.0)) : cell;
    float2 i1 = cell + float2(1.0, 0.0);
    float2 i2 = cell + float2(0.0, 1.0);
    float z0 = origamiVertexZ(i0, aspect, t);
    float z1 = origamiVertexZ(i1, aspect, t);
    float z2 = origamiVertexZ(i2, aspect, t);

    float3 v0 = float3(i0.x + i0.y * 0.5, i0.y * 0.866025, z0);
    float3 v1 = float3(i1.x + i1.y * 0.5, i1.y * 0.866025, z1);
    float3 v2 = float3(i2.x + i2.y * 0.5, i2.y * 0.866025, z2);
    float3 N = normalize(cross(v1 - v0, v2 - v0));
    if (N.z < 0.0) N = -N;

    float3 bary = upper ? float3(f.x + f.y - 1.0, 1.0 - f.y, 1.0 - f.x) : float3(1.0 - f.x - f.y, f.x, f.y);
    float localZ = bary.x * z0 + bary.y * z1 + bary.z * z2;
    float edgeD = min(min(bary.x, bary.y), bary.z);

    // Fine brushed aluminum / handmade washi fiber micro-bump across each facet!
    float grain = (fbm(p * 18.0 + i0 * 1.7) - 0.5) * 0.09;
    float3 N_micro = normalize(N + float3(grain, -grain * 0.7, 0.0));

    float3 mPos = float3(uMouse.x * aspect * 7.5, uMouse.y * 7.5, 2.8);
    float3 sPos = float3(p.x, p.y, localZ);
    float3 L1 = normalize(mPos - sPos);
    float3 L2 = normalize(float3(-0.7, -0.5, 0.85));
    float3 L3 = normalize(float3(0.65, 0.55, 0.65));
    float3 V = float3(0.0, 0.0, 1.0);

    float atten = 1.0 / (1.0 + dot(mPos.xy - p, mPos.xy - p) * 0.055);
    float diff1 = saturate(dot(N_micro, L1));
    float diff2 = saturate(dot(N_micro, L2));
    float diff3 = saturate(dot(N_micro, L3));
    float spec1 = pow(saturate(dot(N_micro, normalize(L1 + V))), 44.0);
    float spec2 = pow(saturate(dot(N_micro, normalize(L2 + V))), 24.0);

    // Valley ambient occlusion: deep folded troughs darken naturally while peaks catch crisp light!
    float ao = saturate(0.42 + localZ * 0.45);
    float3 baseCol = isObsGold ? float3(0.022, 0.021, 0.028) : float3(0.045, 0.062, 0.095);
    float3 keyCol  = isObsGold ? float3(1.0, 0.72, 0.28)    : float3(0.56, 0.84, 1.0);
    float3 rimCol  = isObsGold ? float3(0.36, 0.22, 0.14)   : float3(0.34, 0.28, 0.62);

    float3 col = baseCol * ao * (0.45 + diff2 * 1.15)
               + lerp(rimCol, keyCol, 0.45) * diff1 * atten * ao * 0.85
               + rimCol * diff3 * 0.22
               + keyCol * (spec1 * atten * (1.45 + uAudio.x * 0.9) + spec2 * 0.24);

    // Crisp beveled origami fold-crease specular edges (peaks glow brighter than valleys!)
    float crease = 1.0 - smoothstep(0.005, 0.022, edgeD);
    float isPeak = smoothstep(-0.2, 0.5, localZ);
    col = lerp(col, col * 0.55, crease * (1.0 - isPeak) * 0.65);
    col += keyCol * crease * isPeak * (0.22 + atten * 0.58 + uAudio.z * 0.35);

    float2 vc = (uv - 0.5) * float2(1.06, 1.08);
    col *= saturate(1.0 - 0.24 * dot(vc, vc));
    return float4(finalizeColor(col, inp.pos.xy), 1.0);
}
"#;

// ============================================================================
// 5. TOPOGRAPHIC RELIEF MAP (3D Hillshade + Hypsometric Contours + LIDAR Grid + Sonar)
// ============================================================================
const HLSL_TOPOGRAPHIC_MAP: &str = r#"
float4 PSSimA(PSIn inp) : SV_TARGET { return float4(0.0, 0.0, 0.0, 0.0); }

float topoHeight(float2 p, float t) {
    float2 q = p + float2(sin(t * 0.06) * 0.15, cos(t * 0.05) * 0.12);
    float base = fbm(q * 1.75);
    float ridge = 1.0 - abs(fbm(q * 3.1 + float2(4.2, -1.7)) * 2.0 - 1.0);
    float detail = fbm(q * 7.2 - float2(2.3, 5.1)) * 0.16;
    return base * 0.68 + ridge * ridge * 0.42 + detail;
}

float4 PSDisplay(PSIn inp) : SV_TARGET {
    float2 uv = inp.uv;
    float aspect = uResTime.x / max(uResTime.y, 1.0);
    float t = uResTime.z * max(uSimRes.z, 0.25);
    bool isLidar = (uSimRes.w > 0.5);

    float2 p = (uv - 0.5) * float2(aspect, 1.0);
    float2 m = (uMouse.xy - 0.5) * float2(aspect, 1.0);
    float dm = length(p - m);
    float mAct = uMouseVel.z * uExtra.y;
    float cursorLift = exp(-dm * dm * 12.0) * 0.09 * mAct;

    float e = 0.0028;
    float hC = topoHeight(p, t) + cursorLift;
    float hR = topoHeight(p + float2(e, 0.0), t) + exp(-dot(p + float2(e, 0.0) - m, p + float2(e, 0.0) - m) * 12.0) * 0.09 * mAct;
    float hU = topoHeight(p + float2(0.0, e), t) + exp(-dot(p + float2(0.0, e) - m, p + float2(0.0, e) - m) * 12.0) * 0.09 * mAct;
    float3 N = normalize(float3((hC - hR) / e * 0.16, (hC - hU) / e * 0.16, 1.0));

    // Dramatic grazing directional hillshade (clean cartographic lighting without cursor glow blob)
    float3 Lsun = normalize(float3(-0.65, -0.55, 0.52));
    float3 Lfill = normalize(float3(0.45, 0.35, 0.65));
    float hillshade = saturate(dot(N, Lsun)) * 0.72 + saturate(dot(N, Lfill)) * 0.38;
    float spec = pow(saturate(dot(N, normalize(Lsun + float3(0.0, 0.0, 1.0)))), 28.0);

    // Razor-crisp analytic anti-aliased major, intermediate & fine topographic elevation contours!
    float vFine = hC * 32.0;
    float fineLine = 1.0 - smoothstep(0.42, 1.35, abs(frac(vFine - 0.5) - 0.5) / max(fwidth(vFine), 0.001));
    float vMaj = hC * 6.4;
    float majLine = 1.0 - smoothstep(0.55, 1.65, abs(frac(vMaj - 0.5) - 0.5) / max(fwidth(vMaj), 0.001));

    // Expanding sonar ping waves on click
    float sonar = 0.0;
    for (int r = 0; r < 8; r++) {
        float age = uResTime.z - uRipples[r].z;
        if (age > 0.0 && age < 2.8 && uRipples[r].w > 0.01) {
            float d = length((uv - uRipples[r].xy) * float2(aspect, 1.0));
            sonar += exp(-pow((d - age * 0.34) * 28.0, 2.0)) * exp(-age * 1.1) * uRipples[r].w;
        }
    }

    // Hypsometric valley-to-summit elevation tinting
    float elev = saturate((hC - 0.32) * 1.55);
    float3 lowCol  = isLidar ? float3(0.008, 0.016, 0.020) : float3(0.012, 0.012, 0.015);
    float3 highCol = isLidar ? float3(0.036, 0.115, 0.088) : float3(0.115, 0.075, 0.044);
    float3 lineCol = isLidar ? float3(0.18, 0.98, 0.65)    : float3(1.0, 0.70, 0.28);

    float3 col = lerp(lowCol, highCol, elev) * (0.48 + hillshade * 1.12) + lineCol * spec * 0.14;
    float lineEnergy = 0.42 + sonar * 1.85 + uAudio.x * 0.45;
    col += lineCol * (fineLine * 0.24 + majLine * 0.72) * lineEnergy;
    col += lineCol * sonar * 0.26;

    // Cartographic coordinate micro-crosshairs
    float2 g = abs(frac(p * 10.0) - 0.5);
    float crossPt = (1.0 - smoothstep(0.0, 0.022, min(g.x, g.y))) * (1.0 - smoothstep(0.0, 0.11, max(g.x, g.y)));
    col += lineCol * (crossPt * 0.10);

    return float4(finalizeColor(col, inp.pos.xy), 1.0);
}
"#;

// ============================================================================
// 6. CHISELED BAS-RELIEF (Museum Sculpted Guilloché Rosettes + Acanthus + Gold Gilding AO)
// ============================================================================
const HLSL_CHISELED_RELIEF: &str = r#"
float4 PSSimA(PSIn inp) : SV_TARGET { return float4(0.0, 0.0, 0.0, 0.0); }

float reliefHeight(float2 p, float t) {
    float rC = length(p);
    float aC = atan2(p.y, p.x);

    // Grand central architectural cupola sunburst + concentric engine-turned guilloché rings
    float centerMed = smoothstep(0.32, 0.06, rC);
    float sunFlutes = (0.5 + 0.5 * cos(aC * 24.0)) * smoothstep(0.06, 0.26, rC) * smoothstep(0.34, 0.26, rC) * 0.34;
    float guilloche = sin(rC * 54.0 + sin(aC * 12.0) * 1.6) * 0.08 * smoothstep(0.14, 0.48, rC);

    // Repeating Art-Deco coffered diamond & acanthus rosette tiles outside center
    float2 tp = p * 3.4;
    float2 tile = frac(tp) - 0.5;
    float dDia = abs(tile.x) + abs(tile.y);
    float coffer = floor(saturate(1.0 - dDia * 1.48) * 5.0) / 5.0;
    float bevelRim = exp(-pow((dDia - 0.35) * 32.0, 2.0)) * 0.26;
    float petal = (0.5 + 0.5 * cos(atan2(tile.y, tile.x) * 16.0)) * smoothstep(0.32, 0.08, length(tile)) * 0.22;
    float borderMold = exp(-pow((abs(tile.x) - 0.46) * 48.0, 2.0)) + exp(-pow((abs(tile.y) - 0.46) * 48.0, 2.0));

    float stone = (fbm(p * 32.0) - 0.5) * 0.048;
    float breath = sin(rC * 14.0 - t * 0.25) * 0.04;
    return lerp(coffer * 0.58 + bevelRim + petal + borderMold * 0.14, 0.65 + sunFlutes, centerMed) + guilloche + stone + breath;
}

float4 PSDisplay(PSIn inp) : SV_TARGET {
    float2 uv = inp.uv;
    float aspect = uResTime.x / max(uResTime.y, 1.0);
    float t = uResTime.z * max(uSimRes.z, 0.25);
    bool isSilver = (uSimRes.w > 0.5);

    float2 p = (uv - 0.5) * float2(aspect, 1.0);
    float2 m = (uExtra.y > 0.5) ? ((uMouse.xy - 0.5) * float2(aspect, 1.0)) : float2(sin(t * 0.42) * 0.36, cos(t * 0.30) * 0.22);

    float e = 0.0018;
    float hC = reliefHeight(p, t);
    float hR = reliefHeight(p + float2(e, 0.0), t);
    float hL = reliefHeight(p - float2(e, 0.0), t);
    float hU = reliefHeight(p + float2(0.0, e), t);
    float hD = reliefHeight(p - float2(0.0, e), t);
    float3 N = normalize(float3((hL - hR) / (2.0 * e) * 0.055, (hD - hU) / (2.0 * e) * 0.055, 1.0));

    // Multi-tap cavity curvature for real darkened recessed patina & worn bright gilded ridges!
    float avgH = 0.25 * (hR + hL + hU + hD);
    float cavity = saturate((avgH - hC) * 18.0);
    float ridgeWear = saturate((hC - avgH) * 22.0);
    float ao = saturate(0.28 + hC * 0.85 - cavity * 0.45);

    float3 L = normalize(float3(m - p, 0.30));
    float3 V = float3(0.0, 0.0, 1.0);
    float3 H = normalize(L + V);
    float dm = length(p - m);
    float atten = exp(-dm * dm * 1.4);

    float diff = saturate(dot(N, L));
    float spec = pow(saturate(dot(N, H)), 48.0);
    float specBroad = pow(saturate(dot(N, H)), 14.0);

    float3 patina = isSilver ? float3(0.030, 0.036, 0.048) : float3(0.032, 0.058, 0.052);
    float3 metal  = isSilver ? float3(0.18, 0.20, 0.24)    : float3(0.24, 0.15, 0.08);
    float3 gild   = isSilver ? float3(0.86, 0.92, 1.0)     : float3(1.0, 0.78, 0.42);

    float3 albedo = lerp(patina, metal, ao);
    albedo = lerp(albedo, gild * 0.52, ridgeWear * 0.65);

    float3 col = albedo * (0.20 + diff * (0.58 + atten * 1.48))
               + gild * (specBroad * 0.24 + spec * (0.65 + atten * 1.55 + uAudio.z * 0.5)) * ao;

    for (int r = 0; r < 8; r++) {
        float age = uResTime.z - uRipples[r].z;
        if (age > 0.0 && age < 2.0 && uRipples[r].w > 0.01) {
            float d = length((uv - uRipples[r].xy) * float2(aspect, 1.0));
            col += gild * exp(-pow((d - age * 0.40) * 28.0, 2.0)) * exp(-age * 1.5) * 0.48 * uRipples[r].w;
        }
    }

    float2 vc = (uv - 0.5) * float2(1.06, 1.08);
    col *= saturate(1.0 - 0.24 * dot(vc, vc));
    return float4(finalizeColor(col, inp.pos.xy), 1.0);
}
"#;

// ============================================================================
// 7. KYOTO LANTERN SHADOWBOX (5-Plane Paper-Cut Pagoda + Ribbed Chochin Lanterns + Petals)
// ============================================================================
const HLSL_KYOTO_SHADOWBOX: &str = r#"
float4 PSSimA(PSIn inp) : SV_TARGET { return float4(0.0, 0.0, 0.0, 0.0); }

float4 PSDisplay(PSIn inp) : SV_TARGET {
    float2 uv = inp.uv;
    float aspect = uResTime.x / max(uResTime.y, 1.0);
    float t = uResTime.z * max(uSimRes.z, 0.25);
    bool isIndigo = (uSimRes.w > 0.5);

    float2 baseUv = sceneCoverUv(uv, 0.968);
    float2 artDx = ddx(baseUv);
    float2 artDy = ddy(baseUv);
    float depth = sampleSmoothMask(baseUv).r;

    float2 cam = (uExtra.y > 0.5) ? (clamp(uPan.zw - 0.5, -0.5, 0.5) * 0.016) : float2(sin(t * 0.26) * 0.005, cos(t * 0.20) * 0.0025);
    float2 parUv = clamp(baseUv - cam * (depth - 0.35), float2(0.002, 0.002), float2(0.998, 0.998));

    float3 col = pow(max(tSceneArt.SampleGrad(sClamp, parUv, artDx, artDy).rgb, 0.0), 2.2);
    float4 mask = tSceneMask.SampleLevel(sClamp, parUv, 0.0);
    if (isIndigo) {
        float lum = dot(col, float3(0.3, 0.59, 0.11));
        col = lerp(col, float3(lum * 0.44, lum * 0.72, lum * 1.32), 0.56);
    }

    // Warm glowing interior shoji paper windows breathing softly
    col += float3(1.0, 0.68, 0.26) * mask.g * (0.14 + 0.08 * sin(t * 1.9) + uAudio.x * 0.28);

    // Volumetric glowing twilight mist drifting between cutout shadowbox planes
    float mist = fbm(float2(uv.x * 4.2 - t * 0.08, uv.y * 5.2)) * smoothstep(0.42, 0.84, uv.y) * (1.0 - smoothstep(0.86, 0.99, uv.y));
    float3 mistCol = isIndigo ? float3(0.16, 0.30, 0.52) : float3(0.54, 0.24, 0.18);
    col += mistCol * mist * 0.22 * (1.0 - depth * 0.50);

    // 5 richly detailed ribbed Chochin paper lanterns with tassels swaying along sagging overhead cord!
    float2 lPos[5] = {
        float2(0.24, 0.21), float2(0.37, 0.245), float2(0.50, 0.255), float2(0.63, 0.245), float2(0.76, 0.21)
    };
    float3 lWarm = isIndigo ? float3(1.0, 0.74, 0.34) : float3(1.0, 0.34, 0.14);
    float3 lCore = float3(1.0, 0.94, 0.70);
    for (int i = 0; i < 5; i++) {
        float fi = (float)i;
        float sway = sin(t * (1.1 + fi * 0.16) + fi * 1.8) * 0.011 + clamp(uMouseVel.x, -1.5, 1.5) * 0.008 * uExtra.y;
        float2 lp = lPos[i] + float2(sway, 0.0) - cam * 0.62;
        float2 q = (uv - lp) * float2(aspect, 1.0);
        // Hanging cord & bottom golden silk tassel
        float cord = smoothstep(0.0020, 0.0005, abs(q.x)) * step(q.y, -0.03) * step(-0.09, q.y);
        float tassel = smoothstep(0.0032, 0.0008, abs(q.x - sway * 0.4)) * step(0.036, q.y) * step(q.y, 0.070);
        col = lerp(col, float3(0.025, 0.018, 0.028), cord * 0.85);
        col = lerp(col, float3(0.85, 0.52, 0.18), tassel * 0.85);

        float2 bq = q / float2(0.026, 0.039);
        float dBody = length(bq);
        float halo = exp(-dot(q, q) * 48.0) * (0.86 + 0.14 * sin(t * 2.4 + fi) + uAudio.x * 0.42);
        col += lWarm * halo * 0.36;
        if (dBody < 1.05) {
            float maskL = 1.0 - smoothstep(0.90, 1.05, dBody);
            float ribs = 0.76 + 0.24 * cos(bq.y * 22.0);
            float brushMark = exp(-pow(bq.x * 6.0, 2.0)) * exp(-pow((bq.y - 0.05) * 3.8, 2.0)) * 0.42;
            float3 bodyCol = lerp(lWarm, lCore, smoothstep(0.96, 0.04, dBody)) * ribs * (1.0 - brushMark) * (1.08 + uAudio.x * 0.35);
            float cap = smoothstep(0.76, 0.84, abs(bq.y));
            bodyCol = lerp(bodyCol, float3(0.02, 0.014, 0.022), cap);
            col = lerp(col, bodyCol, maskL);
        }
    }

    // Drifting backlit sakura/maple petals + glowing embers
    float2 ep = uv * float2(aspect, 1.0) * 9.5 + float2(t * 0.16, -t * 0.26);
    float2 eid = floor(ep);
    float2 ef = frac(ep) - 0.5;
    float eh = hash12(eid + 11.4);
    if (eh > 0.80) {
        float2 jit = (hash22(eid + 3.2) - 0.5) * 0.55;
        float d = length((ef - jit) * float2(1.0, 1.8));
        float pet = exp(-d * d * 240.0) * (0.45 + 0.55 * sin(t * 2.8 + eh * 18.0));
        col += lerp(lCore, float3(1.0, 0.65, 0.72), step(0.90, eh)) * pet * 0.52;
    }

    return float4(finalizeArtColor(col, inp.pos.xy), 1.0);
}
"#;

// ============================================================================
// 8. ABYSSAL JELLYFISH & RAYS (3D Translucent Scalloped Bells + Frilled Oral Arms + Nematocyst Beads)
// ============================================================================
const HLSL_ABYSSAL_JELLYFISH: &str = r#"
float4 PSSimA(PSIn inp) : SV_TARGET { return float4(0.0, 0.0, 0.0, 0.0); }

float3 evalJellyfishHD(float2 p, float2 center, float sc, float phase, float t, float3 cBell, float3 cRim, float3 cCore) {
    float2 q = (p - center) / sc;
    float pulse = sin(t * 1.65 + phase);
    q.x /= (1.0 + pulse * 0.14);
    q.y /= (1.0 - pulse * 0.10);
    if (abs(q.x) > 1.05 || q.y < -0.75 || q.y > 2.25) return float3(0.0, 0.0, 0.0);

    // 3D Sculpted Translucent Dome Bell with Scalloped Lappet Margin!
    float ang = atan2(q.y + 0.08, q.x);
    float scallop = 0.025 * cos(q.x * 26.0) * smoothstep(-0.1, 0.22, q.y);
    float2 bq = float2(q.x, (q.y + 0.08) * 1.20);
    float rBell = length(bq) + scallop;
    float bellCut = smoothstep(0.24 + scallop, -0.02, q.y);

    float3 outCol = float3(0.0, 0.0, 0.0);
    if (rBell < 0.62 && q.y < 0.30) {
        // Real 3D hemisphere normal for glossy translucent gelatin Fresnel rim & radial canals!
        float rNorm = saturate(rBell / 0.56);
        float nz = sqrt(max(0.0, 1.0 - rNorm * rNorm));
        float fresnel = pow(1.0 - nz, 2.4) * smoothstep(0.60, 0.52, rBell) * bellCut;
        float canals = (0.55 + 0.45 * pow(0.5 + 0.5 * cos(q.x * 36.0 / max(nz, 0.35)), 2.0)) * smoothstep(0.56, 0.06, rBell) * bellCut;
        // Glowing 4-lobe internal clover gonads inside bell apex
        float gonad = exp(-pow(length(float2(abs(q.x) - 0.14, q.y + 0.16)) * 9.5, 2.0));
        // Dancing caustic specular across top of gelatinous dome
        float causticSpec = pow(saturate(nz), 5.0) * (0.5 + 0.5 * sin(q.x * 18.0 + t * 2.5)) * bellCut;
        // Scalloped luminous skirt rim
        float frill = exp(-pow((q.y - 0.14 - sin(q.x * 22.0 + t * 2.2 + phase) * 0.028) * 32.0, 2.0)) * smoothstep(0.55, 0.38, abs(q.x));

        outCol += cBell * (canals * 0.28 + fresnel * 1.15 + causticSpec * 0.25);
        outCol += cCore * (gonad * 0.95 + frill * 0.85);
    }

    // 3 Frilled Translucent Ribbon Oral Arms hanging from center + 6 fine beaded Nematocyst Filaments!
    if (q.y > 0.04 && q.y < 2.15) {
        float fade = smoothstep(2.15, 0.30, q.y) * smoothstep(0.04, 0.22, q.y);
        for (int oi = 0; oi < 3; oi++) {
            float fo = (float)oi - 1.0;
            float wave = sin(q.y * 5.8 - t * 2.1 + phase + fo * 1.4) * (0.055 + q.y * 0.045);
            float ribbonW = 0.045 + 0.025 * sin(q.y * 18.0 - t * 3.0 + fo);
            float dO = abs(q.x - (fo * 0.12 + wave));
            float rib = exp(-pow(dO / ribbonW, 2.0)) * (0.6 + 0.4 * sin(q.y * 28.0 + fo)) * fade;
            outCol += lerp(cCore, cRim, 0.55) * rib * 0.38;
        }
        for (int ti = 0; ti < 6; ti++) {
            float ft = ((float)ti - 2.5) * 0.15;
            float wave = sin(q.y * 7.2 - t * 2.6 + phase + (float)ti * 1.15) * (0.065 + q.y * 0.06);
            float dT = abs(q.x - (ft + wave));
            float beads = 0.55 + 0.45 * pow(0.5 + 0.5 * sin(q.y * 42.0 - t * 4.0 + (float)ti * 2.0), 4.0);
            outCol += lerp(cBell, cRim, 0.4) * exp(-dT * dT * 2600.0) * fade * beads * 0.48;
        }
    }
    return outCol;
}

float4 PSDisplay(PSIn inp) : SV_TARGET {
    float2 uv = inp.uv;
    float aspect = uResTime.x / max(uResTime.y, 1.0);
    float t = uResTime.z * max(uSimRes.z, 0.25);
    bool isCoral = (uSimRes.w > 0.5);

    float2 p = uv * float2(aspect, 1.0);
    float2 m = uMouse.xy * float2(aspect, 1.0);
    float2 cam = (uExtra.y > 0.5) ? ((uMouse.xy - 0.5) * 0.085) : float2(0.0, 0.0);

    float3 topCol = isCoral ? float3(0.022, 0.038, 0.095) : float3(0.010, 0.068, 0.125);
    float3 botCol = float3(0.002, 0.008, 0.020);
    float3 col = lerp(topCol, botCol, pow(uv.y, 0.80));

    // Volumetric Tyndall ocean sun-rays & surface caustic glow
    float rayX = (uv.x - 0.5) * aspect - uv.y * 0.28 - cam.x * 0.45;
    float shafts = pow(0.5 + 0.5 * sin(rayX * 10.0 + t * 0.38), 2.0) * (0.5 + 0.5 * sin(rayX * 17.0 - t * 0.29));
    shafts *= smoothstep(0.95, 0.0, uv.y) * (0.45 + 0.55 * fbm(float2(rayX * 3.8, uv.y * 2.2 - t * 0.12)));
    float3 rayCol = isCoral ? float3(0.32, 0.45, 0.82) : float3(0.14, 0.72, 0.90);
    col += rayCol * shafts * 0.26;

    // Distant abyssal seabed rock & swaying kelp silhouettes at bottom corners
    float kelp = 0.88 - 0.06 * sin(p.x * 4.5 - cam.x * 2.0) - 0.04 * fbm(p * 6.0);
    if (uv.y > kelp) {
        col = lerp(col, float3(0.004, 0.010, 0.022), smoothstep(kelp, kelp + 0.03, uv.y));
    }

    float3 cBell = isCoral ? float3(0.96, 0.34, 0.72) : float3(0.14, 0.88, 1.0);
    float3 cRim  = isCoral ? float3(0.54, 0.32, 1.0)  : float3(0.52, 0.46, 1.0);
    float3 cCore = isCoral ? float3(1.0, 0.78, 0.42)  : float3(0.92, 0.52, 1.0);

    for (int i = 0; i < 6; i++) {
        float fi = (float)i;
        float depth = lerp(0.38, 1.0, fi / 5.0);
        float sc = lerp(0.072, 0.195, depth);
        float bx = frac(0.11 + fi * 0.175 + sin(t * 0.055 + fi * 2.3) * 0.06) * aspect;
        float by = frac(0.88 - fi * 0.16 - t * (0.016 + depth * 0.013));
        float2 jc = float2(bx, by) - cam * (depth * 1.15);
        float2 away = jc - m;
        float dM = length(away);
        jc += (away / max(dM, 0.05)) * exp(-dM * dM * 8.0) * 0.09 * uMouseVel.z * uExtra.y;
        col += evalJellyfishHD(p, jc, sc, fi * 1.6, t, cBell, cRim, cCore) * (0.48 + depth * 0.72) * (1.0 + uAudio.x * 0.42);
    }

    // Bioluminescent marine snow & drifting micro-plankton
    float2 sp = p * 16.0 + float2(t * 0.05, -t * 0.12);
    float2 sid = floor(sp);
    float sh = hash12(sid + 7.1);
    if (sh > 0.76) {
        float d = length(frac(sp) - 0.5 - (hash22(sid + 2.9) - 0.5) * 0.62);
        col += lerp(cBell, cCore, frac(sh * 9.3)) * exp(-d * d * 260.0) * (0.35 + 0.65 * sin(t * 2.8 + sh * 24.0)) * 0.48;
    }
    return float4(finalizeColor(col, inp.pos.xy), 1.0);
}
"#;

// ============================================================================
// 9. COSMIC NEBULA STARFIELD (JWST Pillars of Creation + Spiral Galaxy + 6-Point Star Spikes)
// ============================================================================
const HLSL_COSMIC_NEBULA: &str = r#"
float4 PSSimA(PSIn inp) : SV_TARGET { return float4(0.0, 0.0, 0.0, 0.0); }

float3 starLayerJWST(float2 p, float scale, float t, float seed, bool withSpikes) {
    float2 q = p * scale;
    float2 id = floor(q);
    float2 f = frac(q) - 0.5;
    float h = hash12(id + seed);
    if (h < 0.79) return float3(0.0, 0.0, 0.0);
    float2 lp = f - (hash22(id + seed * 3.1) - 0.5) * 0.64;
    float d = length(lp);
    float tw = 0.68 + 0.32 * sin(t * (1.6 + h * 3.0) + h * 40.0);
    float core = exp(-d * d * 560.0) * tw;
    float halo = exp(-d * d * 42.0) * tw * 0.24;
    float spike = 0.0;
    if (withSpikes && h > 0.945) {
        // Authentic 6-point James Webb Space Telescope hex-mirror diffraction spikes!
        float s1 = exp(-abs(lp.y) * 95.0) * exp(-abs(lp.x) * 6.0);
        float2 r1 = float2(lp.x * 0.5 - lp.y * 0.866, lp.x * 0.866 + lp.y * 0.5);
        float2 r2 = float2(lp.x * 0.5 + lp.y * 0.866, -lp.x * 0.866 + lp.y * 0.5);
        float s2 = exp(-abs(r1.y) * 95.0) * exp(-abs(r1.x) * 6.5);
        float s3 = exp(-abs(r2.y) * 95.0) * exp(-abs(r2.x) * 6.5);
        spike = (s1 + s2 + s3) * 0.62 * tw;
    }
    float3 starCol = lerp(float3(0.68, 0.84, 1.0), float3(1.0, 0.82, 0.58), frac(h * 19.3));
    return starCol * (core + halo + spike) * lerp(0.42, 1.55, frac(h * 7.7));
}

float4 PSDisplay(PSIn inp) : SV_TARGET {
    float2 uv = inp.uv;
    float aspect = uResTime.x / max(uResTime.y, 1.0);
    float t = uResTime.z * max(uSimRes.z, 0.25);
    bool isCarina = (uSimRes.w > 0.5);

    float2 p = (uv - 0.5) * float2(aspect, 1.0);
    float2 cam = (uExtra.y > 0.5) ? ((uMouse.xy - 0.5) * 0.14) : float2(sin(t * 0.15) * 0.04, cos(t * 0.12) * 0.03);

    float3 col = float3(0.004, 0.005, 0.012);

    // Distant tilted golden-blue spiral galaxy glowing in upper-left background
    float2 gp = (p - float2(-0.46, -0.22) + cam * 0.18);
    float2 gr = float2(gp.x * 0.85 - gp.y * 0.52, (gp.x * 0.52 + gp.y * 0.85) * 2.4);
    float gd = length(gr);
    float gAng = atan2(gr.y, gr.x);
    float arms = 0.5 + 0.5 * cos(gAng * 2.0 - gd * 28.0);
    col += lerp(float3(0.45, 0.65, 1.0), float3(1.0, 0.82, 0.58), exp(-gd * 9.0)) * exp(-gd * 7.5) * (0.45 + 0.55 * arms) * 0.42;

    // Volumetric JWST "Pillars of Creation" ionized cosmic clouds & dark backlit dust columns!
    float2 np = p * 1.45 - cam * 0.42;
    float2 warp = float2(fbm(np * 1.8 + float2(t * 0.02, 1.4)), fbm(np * 1.8 + float2(5.1, -t * 0.018)));
    float n1 = fbm(np * 2.2 + warp * 1.65);
    float n2 = fbm(np * 4.0 - warp * 1.25 + float2(2.4, 6.2));

    float3 nebBlue = isCarina ? float3(0.05, 0.42, 0.58) : float3(0.18, 0.24, 0.68);
    float3 nebGold = isCarina ? float3(0.88, 0.44, 0.14) : float3(0.92, 0.48, 0.22);
    float3 nebMag  = isCarina ? float3(0.16, 0.78, 0.82) : float3(0.56, 0.16, 0.58);

    col += nebBlue * smoothstep(0.24, 0.76, n1) * 0.62;
    col += nebMag  * smoothstep(0.36, 0.82, n2) * (0.42 + uAudio.y * 0.35);

    // Sculpted backlit dark molecular dust pillars rising from bottom-right with blazing ionized rims!
    float pField = fbm(float2(np.x * 2.6 + np.y * 0.55, np.y * 1.4 - t * 0.015) + warp * 0.85);
    float pillarShape = smoothstep(-0.22, 0.48, p.y + (pField - 0.5) * 0.55) * smoothstep(-0.35, 0.45, p.x + 0.25);
    float pillarCore = smoothstep(0.42, 0.68, pField * pillarShape);
    float pillarRim = smoothstep(0.28, 0.46, pField * pillarShape) * (1.0 - pillarCore);
    col = lerp(col, float3(0.018, 0.010, 0.014) + nebGold * 0.08, pillarCore * 0.88);
    col += nebGold * pillarRim * (1.45 + uAudio.x * 0.65);

    // 3 parallax depth starfields (nearest layer renders crisp 6-point JWST diffraction spikes!)
    col += starLayerJWST(p - cam * 0.22, 24.0, t, 1.7, false) * 0.55;
    col += starLayerJWST(p - cam * 0.58, 13.5, t, 5.3, false) * 0.85;
    col += starLayerJWST(p - cam * 1.12, 6.8,  t, 9.1, true)  * 1.25;

    for (int r = 0; r < 8; r++) {
        float age = uResTime.z - uRipples[r].z;
        if (age > 0.0 && age < 2.6 && uRipples[r].w > 0.01) {
            float d = length((uv - uRipples[r].xy) * float2(aspect, 1.0));
            col += lerp(nebGold, nebBlue, 0.4) * exp(-pow((d - age * 0.38) * 24.0, 2.0)) * exp(-age * 1.2) * 0.72 * uRipples[r].w;
        }
    }

    return float4(finalizeColor(col, inp.pos.xy), 1.0);
}
"#;

// ============================================================================
// 10. BOKEH CITY OVERLOOK (Penthouse Rain Window + Skyscraper Windows + 7-Blade Cinema Bokeh)
// ============================================================================
const HLSL_BOKEH_OVERLOOK: &str = r#"
float4 PSSimA(PSIn inp) : SV_TARGET {
    float2 uv = inp.uv;
    float aspect = uResTime.x / max(uResTime.y, 1.0);
    float dt = uResTime.w;
    if (uExtra.x < 1.5) return float4(0.65, 0.0, 0.0, 0.0);
    float4 cur = tSimA.Sample(sClamp, uv);
    float fog = saturate(cur.r + dt * 0.032);
    if (uExtra.y > 0.5 && uMouseVel.z > 0.12) {
        float d = distToSeg(uv, uMouse.zw, uMouse.xy, aspect);
        fog = max(fog - exp(-d * d * 195.0) * (0.28 + dt * 11.0), 0.0);
    }
    for (int r = 0; r < 8; r++) {
        float age = uResTime.z - uRipples[r].z;
        if (age > 0.0 && age < 0.22 && uRipples[r].w > 0.01) {
            float d = length((uv - uRipples[r].xy) * float2(aspect, 1.0));
            fog = max(fog - exp(-d * d * 95.0) * 0.65, 0.0);
        }
    }
    return float4(fog, 0.0, 0.0, 0.0);
}

// Cinema lens hexagonal/circular bokeh with optical spherical-aberration bright outer rim!
float3 evalCinemaBokeh(float2 p, float scale, float blur, float t, bool isGold, float seed) {
    float2 q = p * scale;
    float2 id = floor(q);
    float2 f = frac(q) - 0.5;
    float h = hash12(id + seed);
    if (h < 0.58) return float3(0.0, 0.0, 0.0);
    float2 lp = f - (hash22(id + seed * 4.3) - 0.5) * 0.52;
    // Slight hexagonal 6-blade iris aperture shaping
    float dCirc = length(lp);
    float a = atan2(lp.y, lp.x);
    float hex = cos(floor(0.5 + a / 1.0472) * 1.0472 - a) * dCirc;
    float d = lerp(dCirc, hex, 0.35);

    float rad = lerp(0.08, 0.24, frac(h * 9.1)) * (0.72 + blur * 1.25);
    float disc = 1.0 - smoothstep(rad * 0.72, rad, d);
    float rim = smoothstep(rad * 0.60, rad * 0.90, d) * disc;
    float tw = 0.78 + 0.22 * sin(t * (1.2 + h * 2.2) + h * 20.0);

    float3 c1 = isGold ? float3(1.0, 0.74, 0.30) : float3(0.16, 0.88, 1.0);
    float3 c2 = isGold ? float3(1.0, 0.38, 0.22) : float3(1.0, 0.26, 0.58);
    float3 c3 = float3(1.0, 0.88, 0.56);
    float3 bCol = (frac(h * 3.7) < 0.33) ? c1 : ((frac(h * 3.7) < 0.66) ? c2 : c3);
    return bCol * (disc * (0.42 - blur * 0.14) + rim * 0.52) * tw;
}

float4 PSDisplay(PSIn inp) : SV_TARGET {
    float2 uv = inp.uv;
    float aspect = uResTime.x / max(uResTime.y, 1.0);
    float t = uResTime.z * max(uSimRes.z, 0.25);
    bool isGold = (uSimRes.w > 0.5);

    float fog = tSimA.Sample(sClamp, uv).r;
    float2 cam = (uExtra.y > 0.5) ? ((uMouse.xy - 0.5) * 0.08) : float2(sin(t * 0.22) * 0.02, 0.0);
    float2 p = uv * float2(aspect, 1.0);

    // Clear gravity rain rivulets streaking downward through frosted condensation!
    float riv = 0.0;
    float2 rGrid = uv * float2(aspect * 16.0, 5.0);
    float rColH = hash12(float2(floor(rGrid.x), 3.7));
    if (rColH > 0.45) {
        float wx = sin(uv.y * 22.0 + rColH * 18.0) * 0.12;
        float distR = abs(frac(rGrid.x) - 0.5 - wx);
        float dropY = frac(t * (0.09 + rColH * 0.08) + rColH);
        float trail = smoothstep(0.06, 0.015, distR) * smoothstep(dropY, dropY - 0.35, uv.y) * step(uv.y, dropY);
        riv = trail;
    }
    fog = max(fog - riv * 0.85, 0.0);

    // Deep metropolitan dusk sky + horizon light pollution glow
    float3 skyTop = isGold ? float3(0.024, 0.020, 0.044) : float3(0.008, 0.014, 0.036);
    float3 skyBot = isGold ? float3(0.18, 0.075, 0.048)  : float3(0.042, 0.040, 0.115);
    float3 col = lerp(skyTop, skyBot, smoothstep(0.0, 0.72, uv.y));

    // Detailed multi-depth city skyscrapers with lit office window grids & blinking red spire beacons!
    float2 bp = p - cam * 0.28;
    float bx = floor(bp.x * 11.0);
    float bfx = frac(bp.x * 11.0);
    float bh = 0.22 + hash12(float2(bx, 3.7)) * 0.46;
    if (uv.y > 1.0 - bh) {
        col = lerp(float3(0.012, 0.016, 0.028), col * 0.32, 0.35);
        float2 wg = frac(float2(bfx * 6.0, uv.y * 54.0));
        float wh = hash12(float2(bx * 13.0 + floor(bfx * 6.0), floor(uv.y * 54.0)));
        if (wh > 0.62 && wg.x > 0.22 && wg.x < 0.78 && wg.y > 0.25 && wg.y < 0.75) {
            float3 wCol = (wh > 0.86) ? float3(1.0, 0.76, 0.38) : float3(0.55, 0.78, 1.0);
            col += wCol * (0.42 - fog * 0.22);
        }
    } else if (abs(bfx - 0.5) < 0.04 && uv.y > 1.0 - bh - 0.05) {
        // Blinking red skyscraper spire beacon
        float blink = 0.35 + 0.65 * pow(0.5 + 0.5 * sin(t * 3.0 + bx * 2.1), 4.0);
        float dB = length(float2((bfx - 0.5) * 0.09, uv.y - (1.0 - bh - 0.05)));
        col += float3(1.0, 0.14, 0.18) * exp(-dB * dB * 6500.0) * blink;
    }

    // Distant glowing expressway traffic streaks at bottom of skyline
    if (uv.y > 0.78) {
        float lane = sin(uv.y * 120.0) * 0.5 + 0.5;
        float carHead = pow(0.5 + 0.5 * sin(p.x * 18.0 - t * 4.5 + floor(uv.y * 14.0)), 8.0);
        float carTail = pow(0.5 + 0.5 * sin(p.x * 16.0 + t * 3.8 + floor(uv.y * 14.0)), 8.0);
        col += (float3(1.0, 0.88, 0.62) * carHead + float3(1.0, 0.16, 0.18) * carTail) * lane * smoothstep(0.78, 0.90, uv.y) * 0.32;
    }

    // 3 parallax depth layers of cinema lens bokeh (crisp & jewel-like where wiped clear!)
    float blur = fog * 0.82;
    float yBand = smoothstep(0.18, 0.46, uv.y);
    col += evalCinemaBokeh(p - cam * 0.25, 9.5, blur, t, isGold, 1.3) * yBand * 0.55;
    col += evalCinemaBokeh(p - cam * 0.58, 6.0, blur, t, isGold, 5.7) * yBand * 0.85;
    col += evalCinemaBokeh(p - cam * 0.95, 3.8, blur, t, isGold, 11.2) * smoothstep(0.34, 0.68, uv.y) * (0.98 + uAudio.x * 0.45);

    // Subtle frosted condensation veil
    float frostTex = fbm(p * 22.0);
    float3 frostCol = isGold ? float3(0.13, 0.10, 0.11) : float3(0.08, 0.11, 0.17);
    col = lerp(col, col * 0.72 + frostCol * (0.34 + frostTex * 0.20), fog * 0.58);
    col += float3(0.65, 0.82, 1.0) * riv * 0.12;

    return float4(finalizeColor(col, inp.pos.xy), 1.0);
}
"#;

// ============================================================================
// 11. 3D STELLARIUM SKY DOME (24 Real J2000 Constellations + 3D Planetarium Camera!)
// ============================================================================
const HLSL_CONSTELLATION_ATLAS: &str = r#"
float4 PSSimA(PSIn inp) : SV_TARGET { return float4(0.0, 0.0, 0.0, 0.0); }

float2 dirToEqUv(float3 d) {
    float dec = asin(clamp(d.y, -1.0, 1.0));
    float ra = atan2(d.x, d.z);
    return float2(frac(ra / (2.0 * PI)), 0.5 - dec / PI);
}

float4 PSDisplay(PSIn inp) : SV_TARGET {
    float2 uv = inp.uv;
    float aspect = uResTime.x / max(uResTime.y, 1.0);
    float t = uResTime.z;
    bool isGold = (uSimRes.w > 0.5);

    // Exact 3D Stellarium Perspective Camera (inside-looking-out East-left sky) matching `stellarium_project_ra_dec`!
    float mouseW = saturate(uMouseVel.z * uExtra.y);
    float camRa  = 5.55 * (2.0 * PI / 24.0) + t * 0.010 - (uPan.z - 0.5) * 4.40 * mouseW - uPan.x;
    float camDec = clamp(0.08 - (uPan.w - 0.5) * 2.40 * mouseW, -1.32, 1.36);
    float fovTan = 0.95;

    float cd = cos(camDec), sd = sin(camDec);
    float sr = sin(camRa),  cr = cos(camRa);
    float3 fwd   = float3(-cd * sr, sd, cd * cr);
    float3 right = float3(cr, 0.0, sr);
    float3 up    = float3(sd * sr, cd, -sd * cr);

    float2 p = (uv - 0.5) * float2(aspect, 1.0);
    float3 dir = normalize(fwd + right * (p.x * fovTan) - up * (p.y * fovTan));
    float2 eqUv = dirToEqUv(dir);

    // Deep Planetarium Zenith-to-Horizon Sky Dome Gradient
    float3 col = isGold ? float3(0.005, 0.008, 0.020) : float3(0.003, 0.008, 0.024);

    // True 3D J2000 Galactic Plane Milky Way in East-left spherical basis (`[-cd*sin(ra), sd, cd*cos(ra)]`)
    // GNP: RA 12h 51m 26s (192.86°), Dec +27.13°; Galactic Center (Sgr A*): RA 17h 45m 40s (266.42°), Dec -29.01°
    float3 gnp = normalize(float3(0.1981, 0.4560, -0.8677));
    float3 gCenter = normalize(float3(0.8728, -0.4849, -0.0547));
    float3 gEast = normalize(cross(gnp, gCenter));
    float galSinB = dot(dir, gnp);
    float gCx = dot(dir, gCenter);
    float gEx = dot(dir, gEast);
    float galEnv = exp(-galSinB * galSinB * 14.0);
    float coreBoost = 0.65 + 0.85 * pow(saturate(gCx * 0.5 + 0.5), 3.0);
    // Seam-free continuous 3D Galactic coordinates (never jumps at atan2 ±PI!)
    float2 galNoiseUv = float2(gCx * 2.9 + gEx * 2.1, galSinB * 7.2 + gEx * 1.1);
    float mwCloud = fbm(galNoiseUv * 2.2) * 0.65 + fbm(galNoiseUv * 4.8 + float2(gEx * 2.4, 3.1)) * 0.35;
    float darkRift = smoothstep(0.42, 0.66, fbm(galNoiseUv * 6.0 + float2(1.7 - gCx * 1.5, 4.2))) * exp(-galSinB * galSinB * 68.0);
    float3 mwHue = isGold ? float3(0.24, 0.22, 0.38) : float3(0.14, 0.26, 0.48);
    col += mwHue * galEnv * coreBoost * mwCloud * (1.0 - darkRift * 0.78) * 0.46;

    // Iconic Real J2000 Deep-Sky Nebulae (Orion M42, Pleiades M45, Andromeda M31) in East-left coordinates
    float3 oriM42 = normalize(float3(-cos(-0.094) * sin(1.463), sin(-0.094), cos(-0.094) * cos(1.463)));
    float3 m45Dir = normalize(float3(-cos(0.421) * sin(0.992),  sin(0.421),  cos(0.421) * cos(0.992)));
    float3 m31Dir = normalize(float3(-cos(0.720) * sin(0.186),  sin(0.720),  cos(0.720) * cos(0.186)));
    col += float3(0.95, 0.32, 0.58) * pow(saturate(dot(dir, oriM42)), 260.0) * 0.55;
    col += float3(0.26, 0.62, 1.00) * pow(saturate(dot(dir, m45Dir)), 320.0) * 0.52;
    col += float3(0.88, 0.78, 0.62) * pow(saturate(dot(dir, m31Dir)), 240.0) * 0.42;

    // Sample 4K Equirectangular Stellarium Celestial Sphere (`SampleGrad` prevents 1px RA=0h/24h atan2 mip seam!)
    float2 eqDx = ddx(eqUv);
    float2 eqDy = ddy(eqUv);
    if (abs(eqDx.x) > 0.25) eqDx.x = 0.001;
    if (abs(eqDy.x) > 0.25) eqDy.x = 0.001;
    float4 dome = tSceneArt.SampleGrad(sWrap, eqUv, eqDx, eqDy);
    float3 domeLin = pow(max(dome.rgb, 0.0), 2.2);
    if (isGold) {
        float lum = dot(domeLin, float3(0.3, 0.59, 0.11));
        domeLin = lerp(domeLin, float3(1.0, 0.80, 0.44) * lum * 1.35, 0.55);
    }

    // 3D Constellation Hover & Selection Illumination via spherical Voronoi `tSceneMask`!
    float2 mScreen = (uMouse.xy - 0.5) * float2(aspect, 1.0);
    float3 mouseDir = normalize(fwd + right * (mScreen.x * fovTan) - up * (mScreen.y * fovTan));
    float4 pixMask = tSceneMask.SampleLevel(sWrap, eqUv, 0.0);
    float4 curMask = tSceneMask.SampleLevel(sWrap, dirToEqUv(mouseDir), 0.0);
    float cBoost = 0.0;
    if (pixMask.r > 0.005) {
        if (mouseW > 0.12 && abs(pixMask.r - curMask.r) < 0.012) {
            cBoost = pixMask.g * 1.15;
        }
        if (uInteract.z > 0.5 && abs(pixMask.r * 255.0 / 8.0 - uInteract.z) < 0.35) {
            cBoost = max(cBoost, pixMask.g * 1.35);
        }
    }
    // Analytic native-4K/8K subpixel starfield in 3D direction space (always circular & razor-sharp!)
    float3 aDir = abs(dir);
    float2 cubeUv = (aDir.x > aDir.y && aDir.x > aDir.z) ? (dir.yz / max(aDir.x, 1e-4))
                  : (aDir.y > aDir.z ? (dir.xz / max(aDir.y, 1e-4)) : (dir.xy / max(aDir.z, 1e-4)));
    float2 scell = floor(cubeUv * 120.0);
    float2 sfr = frac(cubeUv * 120.0) - 0.5;
    float sh1 = hash12(scell + floor(dot(dir, float3(1.7, 3.1, 5.3)) * 2.0));
    if (sh1 > 0.86) {
        float2 ofs = float2(hash12(scell + 11.3), hash12(scell + 27.9)) - 0.5;
        float sd = length(sfr - ofs * 0.65);
        float core = exp(-sd * sd * 340.0);
        float tw = 0.72 + 0.28 * sin(t * (1.8 + sh1 * 3.0) + sh1 * 40.0);
        float3 sTint = lerp(float3(0.70, 0.84, 1.0), float3(1.0, 0.86, 0.68), hash12(scell + 7.1));
        col += sTint * core * tw * (0.28 + 0.55 * (sh1 - 0.86) / 0.14);
    }

    float twinkle = 0.86 + 0.14 * sin(dir.x * 190.0 + dir.y * 170.0 + t * 2.8) + uAudio.z * 0.35;
    col += domeLin * dome.a * (0.95 + cBoost) * twinkle;

    // Occasional graceful meteor streaking across the 3D sky dome
    float mPhase = frac(t * 0.13);
    if (mPhase < 0.24) {
        float mp = mPhase / 0.24;
        float2 mStart = float2(0.20 + frac(floor(t * 0.13) * 0.41) * 0.52, 0.15);
        float2 mHead = mStart + float2(0.20, 0.11) * mp;
        float2 mTail = mHead - float2(0.075, 0.041);
        float dMet = distToSeg(uv, mTail, mHead, aspect);
        float fadeM = sin(mp * PI) * smoothstep(0.08, 0.0, length((uv - mHead) * float2(aspect, 1.0)));
        col += float3(0.92, 0.96, 1.0) * exp(-dMet * dMet * 95000.0) * fadeM * 0.85;
    }

    // Subtle Stellarium atmospheric twilight horizon glow near bottom of dome
    float horGlow = smoothstep(0.82, 1.0, uv.y);
    col += (isGold ? float3(0.04, 0.03, 0.06) : float3(0.015, 0.04, 0.09)) * horGlow * horGlow;

    // Precision Astronomical Optical Finder Reticle (hairline AA, target-lock tint, 360-edge scan cue)
    float focusMix = saturate(uInteract.w);
    float2 dM = (uv - uMouse.xy) * float2(aspect, 1.0);
    float dm = length(dM);
    if (mouseW > 0.12 && focusMix < 0.25) {
        float pxSize = 1.2 / max(uResTime.y, 720.0);
        float ringOut = exp(-pow((dm - 0.022) / (pxSize * 1.4), 2.0));
        float ringIn  = exp(-pow((dm - 0.008) / (pxSize * 1.4), 2.0)) * 0.65;
        float tickGap = smoothstep(0.012, 0.014, dm) * (1.0 - smoothstep(0.027, 0.030, dm));
        float crossH  = exp(-pow(abs(dM.y) / (pxSize * 1.2), 2.0)) * tickGap;
        float crossV  = exp(-pow(abs(dM.x) / (pxSize * 1.2), 2.0)) * tickGap;
        // Directional edge-orbit glow arc while gliding continuously at screen border
        float edgePan = uPan.y;
        float edgeArc = 0.0;
        if (abs(edgePan) > 0.04) {
            float dirX = sign(edgePan);
            float hemi = smoothstep(-0.1, 0.45, (dM.x / max(dm, 1e-4)) * dirX);
            edgeArc = exp(-pow((dm - 0.030) / (pxSize * 1.8), 2.0)) * hemi * abs(edgePan);
        }
        bool hoverTarget = (mouseW > 0.12 && pixMask.r > 0.005 && abs(pixMask.r - curMask.r) < 0.012 && curMask.g > 0.30);
        float3 baseRet = isGold ? float3(0.98, 0.80, 0.44) : float3(0.56, 0.86, 1.0);
        float3 retCol  = hoverTarget ? float3(1.0, 0.90, 0.48) : baseRet;
        float edgeFade = smoothstep(0.0, 0.012, uMouse.y) * smoothstep(1.0, 0.985, uMouse.y);
        col += retCol * (ringOut * 0.46 + ringIn * 0.35 + (crossH + crossV) * 0.34 + edgeArc * 0.55) * mouseW * edgeFade;
    }

    // Widescreen 4K J2000 Constellation Inspector Modal (`1320x800`, 1.65:1)
    if (focusMix > 0.004) {
        col *= lerp(1.0, 0.24, focusMix);
        float2 center = uInteract.xy;
        float halfH = lerp(0.06, 0.26, focusMix);
        float halfW = halfH * 1.65 / max(aspect, 0.5);
        float2 local = (uv - center) / float2(halfW, halfH);
        float2 cardUv = local * 0.5 + 0.5;
        float2 qBox = abs(local) - float2(0.92, 0.90);
        float roundD = max(length(max(qBox, 0.0)) - 0.06, 0.0);
        col *= (1.0 - exp(-roundD * roundD * 22.0) * focusMix * 0.72);
        if (cardUv.x >= 0.0 && cardUv.x <= 1.0 && cardUv.y >= 0.0 && cardUv.y <= 1.0) {
            float4 ov = tOverlay.Sample(sClamp, cardUv);
            col = lerp(col, pow(max(ov.rgb, 0.0), 2.2), ov.a * focusMix);
        }
    }

    return float4(finalizeArtColor(col, inp.pos.xy), 1.0);
}
"#;

// ============================================================================
// 12. SKELETON WATCH CALIBRE (7 Live Meshing Gears + Coiled Hairspring Tourbillon + Blued Hands)
// ============================================================================
const HLSL_SKELETON_HOROLOGY: &str = r#"
float4 PSSimA(PSIn inp) : SV_TARGET { return float4(0.0, 0.0, 0.0, 0.0); }

float4 evalGearHD(float2 p, float2 c, float rad, float teeth, float rot, float3 metalCol, float2 lightDir, bool isBalance) {
    float2 q = p - c;
    float r = length(q);
    float ang = atan2(q.y, q.x) + rot;
    float toothWave = isBalance ? smoothstep(0.65, 0.88, cos(ang * 16.0)) * 0.055 : smoothstep(-0.22, 0.22, cos(ang * teeth)) * 0.115;
    float outerR = rad + toothWave * rad;
    if (r > outerR + 0.018) return float4(0.0, 0.0, 0.0, 0.0);

    float sh = smoothstep(outerR + 0.014, outerR - 0.006, length(q - float2(0.009, 0.011)));
    float inOuter = 1.0 - smoothstep(outerR - 0.0025, outerR + 0.0025, r);

    float spokeMask = 1.0;
    float hairspring = 0.0;
    if (r > rad * 0.22 && r < rad * 0.78) {
        float sp = abs(sin(ang * (isBalance ? 1.5 : 2.5)));
        spokeMask = 1.0 - smoothstep(0.11, 0.18, sp);
        if (isBalance) {
            // Visible breathing blued-steel Breguet spiral hairspring inside oscillating balance wheel!
            float spiral = abs(frac((r / rad) * 6.5 - ang / (2.0 * PI)) - 0.5);
            hairspring = (1.0 - smoothstep(0.05, 0.14, spiral)) * smoothstep(rad * 0.72, rad * 0.24, r);
        }
    }
    float mask = max(inOuter * spokeMask, hairspring * 0.85);
    if (mask < 0.01) return float4(0.0, 0.0, 0.0, -sh * 0.48);

    // Anisotropic sunray brushed metal shading + gleaming beveled rim anglage
    float bevel = sin(saturate((r - rad * 0.74) / (rad * 0.26)) * PI);
    float3 N = normalize(float3(q.x / max(r, 1e-4) * (0.38 + bevel * 0.55), q.y / max(r, 1e-4) * (0.38 + bevel * 0.55), 1.0));
    float3 L = normalize(float3(lightDir, 0.75));
    float diff = 0.40 + 0.68 * saturate(dot(N, L));
    float spec = pow(saturate(dot(N, normalize(L + float3(0.0, 0.0, 1.0)))), 38.0);
    float aniso = 0.82 + 0.18 * sin(ang * 2.0 + r * 110.0);

    float3 col = metalCol * diff * aniso + float3(1.0, 0.96, 0.88) * spec * 0.85;
    if (hairspring > inOuter * spokeMask) {
        col = float3(0.24, 0.58, 1.0) * (0.75 + 0.35 * spec);
    }
    // Gold chaton collar + deep faceted pigeon-blood ruby pivot jewel
    if (r < rad * 0.18) {
        float jr = r / (rad * 0.18);
        if (jr > 0.72) {
            col = float3(0.90, 0.72, 0.36) * diff;
        } else {
            float jn = jr / 0.72;
            col = lerp(float3(1.0, 0.14, 0.36), float3(0.28, 0.01, 0.07), jn * jn)
                + float3(1.0, 0.78, 0.88) * pow(saturate(1.0 - jn), 4.5);
        }
    }
    return float4(col, mask);
}

float4 PSDisplay(PSIn inp) : SV_TARGET {
    float2 uv = inp.uv;
    float aspect = uResTime.x / max(uResTime.y, 1.0);
    float t = uResTime.z * max(uSimRes.z, 0.25);
    bool isRhodium = (uSimRes.w > 0.5);

    float2 cam = (uExtra.y > 0.5) ? ((uMouse.xy - 0.5) * 0.024) : float2(sin(t * 0.25) * 0.005, 0.0);
    float2 baseUv = clamp(sceneCoverUv(uv, 0.96) - cam * 0.35, float2(0.002, 0.002), float2(0.998, 0.998));
    float3 col = pow(max(tSceneArt.Sample(sClamp, baseUv).rgb, 0.0), 2.2);

    float2 p = uv * float2(aspect, 1.0);
    float2 lightDir = (uMouse.xy - 0.5) * 1.45;
    float boost = 1.0 + uAudio.x * 0.55 + uMouseVel.w * 1.1;

    float3 gold  = isRhodium ? float3(0.58, 0.63, 0.72) : float3(0.88, 0.62, 0.34);
    float3 steel = isRhodium ? float3(0.38, 0.44, 0.54) : float3(0.66, 0.70, 0.78);
    float3 brass = isRhodium ? float3(0.72, 0.78, 0.86) : float3(0.96, 0.78, 0.42);

    // 7 multi-plane interlocking mechanical gears + 4Hz oscillating Breguet balance wheel!
    float4 g0 = evalGearHD(p + cam * 0.14, float2(0.50 * aspect, 0.24), 0.115, 20.0, -t * 0.55 * boost, steel * 0.9, lightDir, false);
    float4 g1 = evalGearHD(p + cam * 0.22, float2(0.50 * aspect, 0.50), 0.225, 34.0,  t * 0.32 * boost, gold, lightDir, false);
    float4 g2 = evalGearHD(p + cam * 0.34, float2(0.28 * aspect, 0.44), 0.148, 22.0, -t * 0.48 * boost + 0.14, steel, lightDir, false);
    float4 g3 = evalGearHD(p + cam * 0.40, float2(0.72 * aspect, 0.46), 0.162, 24.0, -t * 0.44 * boost + 0.22, steel, lightDir, false);
    float4 g4 = evalGearHD(p + cam * 0.52, float2(0.36 * aspect, 0.72), 0.112, 18.0,  t * 0.58 * boost, gold, lightDir, false);
    float4 g5 = evalGearHD(p + cam * 0.52, float2(0.64 * aspect, 0.72), 0.115, 16.0, sin(t * 6.283 * 1.4) * 1.55, brass, lightDir, true);
    float4 g6 = evalGearHD(p + cam * 0.62, float2(0.50 * aspect, 0.50), 0.088, 16.0, -t * 0.84 * boost, steel * 1.1, lightDir, false);

    float4 gears[7] = { g0, g1, g2, g3, g4, g5, g6 };
    for (int i = 0; i < 7; i++) {
        if (gears[i].a < 0.0) col *= (1.0 + gears[i].a);
        else if (gears[i].a > 0.01) col = lerp(col, gears[i].rgb, gears[i].a);
    }

    // Sweeping heat-blued steel cathedral minute & second hands gliding smoothly over central jewel!
    float2 ctr = float2(0.50 * aspect, 0.50) - cam * 0.68;
    float sAng = t * (2.0 * PI / 60.0) - PI * 0.5;
    float mAng = t * (2.0 * PI / 600.0) + 0.65;
    float2 sTip = ctr + float2(cos(sAng), sin(sAng)) * 0.36;
    float2 sTail = ctr - float2(cos(sAng), sin(sAng)) * 0.08;
    float dSec = distToSeg(p / float2(aspect, 1.0), sTail / float2(aspect, 1.0), sTip / float2(aspect, 1.0), aspect);
    float secM = 1.0 - smoothstep(0.0022, 0.0042, dSec);
    float2 mTip = ctr + float2(cos(mAng), sin(mAng)) * 0.28;
    float dMin = distToSeg(p / float2(aspect, 1.0), ctr / float2(aspect, 1.0), mTip / float2(aspect, 1.0), aspect);
    float minM = 1.0 - smoothstep(0.0045, 0.0075, dMin);
    col = lerp(col, float3(0.18, 0.44, 0.92), saturate(minM * 0.90));
    col = lerp(col, float3(0.95, 0.36, 0.24), saturate(secM * 0.95));

    // Domed anti-reflective sapphire crystal blue-white crescent arc glare
    float arc = exp(-pow(length((uv - float2(0.28, -0.20)) * float2(aspect, 1.0)) - 0.80, 2.0) * 34.0);
    col += float3(0.65, 0.84, 1.0) * arc * 0.095;

    return float4(finalizeArtColor(col, inp.pos.xy), 1.0);
}
"#;

// ============================================================================
// 13. SUNSET SEA VIADUCT (4K Shinkai Cumulus + Stone Viaduct + Detailed Coastal Train & Waves!)
// ============================================================================
const HLSL_SUNSET_SEA_TRAIN: &str = r#"
float4 PSSimA(PSIn inp) : SV_TARGET {
    float2 uv = inp.uv;
    float2 px = 1.0 / uSimRes.xy;
    float aspect = uResTime.x / max(uResTime.y, 1.0);
    float dt = uResTime.w;
    if (uExtra.x < 1.5) return float4(0.0, 0.0, 0.0, 0.0);
    float4 cur = tSimA.Sample(sClamp, uv);
    float hL = tSimA.Sample(sClamp, uv - float2(px.x, 0.0)).x;
    float hR = tSimA.Sample(sClamp, uv + float2(px.x, 0.0)).x;
    float hU = tSimA.Sample(sClamp, uv - float2(0.0, px.y)).x;
    float hD = tSimA.Sample(sClamp, uv + float2(0.0, px.y)).x;
    float hNext = (2.0 * cur.x - cur.y + 0.22 * ((hL + hR + hU + hD) - 4.0 * cur.x)) * 0.978;
    float inSea = smoothstep(0.62, 0.66, uv.y);
    if (uExtra.y > 0.5 && uMouseVel.z > 0.12) {
        float d = distToSeg(uv, uMouse.zw, uMouse.xy, aspect);
        hNext += exp(-d * d * 260.0) * clamp(length(uMouseVel.xy), 0.05, 1.2) * dt * 1.7 * inSea;
    }
    for (int r = 0; r < 8; r++) {
        float age = uResTime.z - uRipples[r].z;
        if (age > 0.0 && age < 0.18 && uRipples[r].w > 0.01) {
            float d = length((uv - uRipples[r].xy) * float2(aspect, 1.0));
            hNext += exp(-d * d * 200.0) * dt * 4.5 * uRipples[r].w * inSea;
        }
    }
    return float4(clamp(hNext * inSea, -1.0, 1.0), cur.x, 0.0, 0.0);
}

// Evaluates the 4-car articulated Enoden/Kamakura Coastal Commuter Train (`rgba`: rgb + mask)
float4 evalCoastalTrain(float2 uv, float deckY, float t, bool isViolet, float audioMid) {
    float trainTop = deckY - 0.068;
    if (uv.y < trainTop - 0.048 || uv.y > deckY + 0.002) return float4(0.0, 0.0, 0.0, 0.0);

    // Repeating 4-car trainset gliding smoothly rightwards across the viaduct (`trainLen = 0.72` of cycle)
    float cycle = frac(uv.x * 0.52 - t * 0.062);
    if (cycle > 0.68) return float4(0.0, 0.0, 0.0, 0.0);

    float setPos = cycle / 0.68; // 0 = rear tail, 1 = leading cab nose!
    float carIdx = floor(setPos * 4.0);
    float cu = frac(setPos * 4.0); // 0..1 along each car

    // Rooftop diamond/single-arm pantograph on cars 1 & 3 (`trainTop - 0.044 .. trainTop`)
    if (uv.y < trainTop && (carIdx == 1.0 || carIdx == 3.0) && abs(cu - 0.50) < 0.07) {
        float py = (trainTop - uv.y) / 0.042;
        if (py >= 0.0 && py <= 1.0) {
            float arm1 = abs((cu - 0.50) - (0.045 - abs(py - 0.5) * 0.09));
            float arm2 = abs((cu - 0.50) + (0.045 - abs(py - 0.5) * 0.09));
            float pan = 1.0 - smoothstep(0.003, 0.007, min(arm1, arm2));
            float shoe = (1.0 - smoothstep(0.90, 1.0, py)) * step(0.86, py) * step(abs(cu - 0.50), 0.035);
            float m = saturate(pan + shoe);
            if (m > 0.02) return float4(float3(0.14, 0.14, 0.20), m);
        }
    }
    if (uv.y < trainTop) return float4(0.0, 0.0, 0.0, 0.0);

    float ty = (uv.y - trainTop) / 0.068; // 0 = roof crown, 1 = rail top!

    // Articulated dark rubber gangway bellows between coupled cars, sloped aerodynamic nose/tail at ends!
    bool isLead = (carIdx == 3.0);
    bool isTail = (carIdx == 0.0);
    float noseCut = 0.0;
    if (isLead && cu > 0.90) noseCut = ((cu - 0.90) / 0.10) * 0.35;
    if (isTail && cu < 0.10) noseCut = ((0.10 - cu) / 0.10) * 0.35;
    if (ty < noseCut * (1.0 - ty * 0.8)) return float4(0.0, 0.0, 0.0, 0.0);

    // Undercarriage zone (`ty ∈ 0.84..1.0`): bogie wheel trucks & equipment boxes (see sky/sea between bogies!)
    if (ty > 0.85) {
        bool inBogie = (cu > 0.08 && cu < 0.28) || (cu > 0.72 && cu < 0.92);
        bool inUnderBox = (cu > 0.38 && cu < 0.62) && (ty < 0.94);
        if (!inBogie && !inUnderBox) return float4(0.0, 0.0, 0.0, 0.0);
        return float4(float3(0.035, 0.030, 0.048), 1.0);
    }

    // Inter-car coupled gangway (`cu < 0.028 || cu > 0.972`)
    if ((!isTail && cu < 0.028) || (!isLead && cu > 0.972)) {
        if (ty < 0.10) return float4(0.0, 0.0, 0.0, 0.0);
        return float4(float3(0.05, 0.045, 0.07), 0.96);
    }

    // Rooftop silver HVAC pods (`ty < 0.13`)
    if (ty < 0.13) {
        bool acPod = (abs(cu - 0.28) < 0.11) || (abs(cu - 0.72) < 0.11);
        if (!acPod && ty < 0.065) return float4(0.0, 0.0, 0.0, 0.0);
        float3 roofCol = acPod ? float3(0.42, 0.38, 0.48) : float3(0.28, 0.24, 0.34);
        return float4(roofCol, 1.0);
    }

    // Classic Two-Tone Japanese Coastal Livery: Warm Ivory upper band + Kamakura Emerald (or Vermilion) lower skirt!
    float3 upperIvory = float3(0.88, 0.80, 0.68);
    float3 lowerSkirt = isViolet ? float3(0.58, 0.14, 0.22) : float3(0.07, 0.26, 0.22);
    float3 goldStripe = float3(0.94, 0.68, 0.28);

    float3 body = (ty < 0.58) ? upperIvory * 0.46 : lowerSkirt;
    if (ty >= 0.56 && ty <= 0.62) body = goldStripe * 0.72;

    // 7 Panoramic Passenger Windows + Sliding Doors per car with warm amber interior & passenger silhouettes!
    if (ty > 0.22 && ty < 0.54 && cu > 0.07 && cu < 0.93) {
        float wSlot = frac((cu - 0.07) / 0.86 * 7.0);
        if (wSlot > 0.13 && wSlot < 0.87) {
            float3 glow = lerp(float3(1.0, 0.66, 0.24), float3(1.0, 0.90, 0.58), sin(wSlot * PI)) * (1.05 + audioMid * 0.32);
            // Subtle seated passenger head & shoulder silhouette in half the windows!
            float pHash = hash12(float2(carIdx * 7.0 + floor((cu - 0.07) / 0.86 * 7.0), 3.7));
            if (pHash > 0.42 && ty > 0.36 && abs(wSlot - 0.52) < 0.18) {
                glow *= 0.26;
            }
            body = glow;
        }
    }

    // Glowing Twin Warm Headlights on Lead Nose & Red Tail Lamps on Rear Car!
    if (isLead && cu > 0.93 && ty > 0.58 && ty < 0.72) {
        body = float3(1.0, 0.95, 0.78) * 1.8;
    }
    if (isTail && cu < 0.07 && ty > 0.60 && ty < 0.70) {
        body = float3(1.0, 0.16, 0.18) * 1.4;
    }
    return float4(body, 1.0);
}

// Evaluates infinite-resolution volumetric Makoto Shinkai cumulus clouds for BOTH sky & water reflections!
float4 evalShinkaiCumulus(float2 pUv, float t, bool isViolet) {
    if (pUv.y > 0.59) return float4(0.0, 0.0, 0.0, 0.0);
    float drift = t * 0.008;
    float2 warp = float2(fbm(pUv * 4.5 + float2(drift, 1.2)), fbm(pUv * 4.5 + float2(3.7, -drift))) - 0.5;
    float2 q = float2(pUv.x + drift, pUv.y) + warp * 0.038;

    // Three dramatic towering cumulonimbus cloud banks summed smoothly (ZERO C1 crease!)
    float cLeft  = exp(-pow((pUv.x - 0.24) / 0.22, 2.0) - pow((pUv.y - 0.35) / 0.16, 2.0));
    float cRight = exp(-pow((pUv.x - 0.82) / 0.24, 2.0) - pow((pUv.y - 0.34) / 0.18, 2.0));
    float cHigh  = exp(-pow((pUv.x - 0.52) / 0.20, 2.0) - pow((pUv.y - 0.20) / 0.11, 2.0)) * 0.65;
    float dome   = saturate(cLeft + cRight + cHigh);

    float f1 = fbm(q * float2(6.5, 9.5) + float2(1.4, -0.8));
    float f2 = fbm(q * float2(15.0, 22.0) + float2(-2.3, 3.1));
    float billow = f1 * 0.66 + f2 * 0.34;
    float density = smoothstep(0.36, 0.74, dome * 0.82 + billow * 0.56 - (pUv.y * 0.18));
    if (density < 0.01) return float4(0.0, 0.0, 0.0, 0.0);

    // Smooth solar backlighting toward `(0.58, 0.555)` for luminous cream-gold Shinkai rims
    float2 sunOff = float2(0.58, 0.555) - pUv;
    float sunLen = max(length(sunOff), 0.02);
    float2 toSun = sunOff / sunLen;
    float2 qSun = q + toSun * 0.022;
    float fSun = fbm(qSun * float2(6.5, 9.5) + float2(1.4, -0.8)) * 0.66 + fbm(qSun * float2(15.0, 22.0) + float2(-2.3, 3.1)) * 0.34;
    float rim = saturate((billow - fSun) * 3.2 + exp(-sunLen * 2.8) * 0.65);

    float3 shadowCol = isViolet ? float3(0.18, 0.14, 0.34) : float3(0.24, 0.16, 0.34);
    float3 midCol    = isViolet ? float3(0.68, 0.36, 0.52) : float3(0.86, 0.42, 0.36);
    float3 sunRim    = float3(1.00, 0.88, 0.62);

    float vertLit = saturate((0.55 - pUv.y) * 2.2) * 0.35 + rim * 0.75;
    float3 cldCol = lerp(shadowCol, midCol, smoothstep(0.22, 0.62, vertLit + f2 * 0.25));
    cldCol = lerp(cldCol, sunRim, pow(saturate(rim), 1.4));
    return float4(cldCol, density * 0.88);
}

float4 PSDisplay(PSIn inp) : SV_TARGET {
    float2 uv = inp.uv;
    float aspect = uResTime.x / max(uResTime.y, 1.0);
    float t = uResTime.z * max(uSimRes.z, 0.25);
    bool isViolet = (uSimRes.w > 0.5);

    float2 baseUv = sceneCoverUv(uv, 0.965);
    float2 artDx = ddx(baseUv);
    float2 artDy = ddy(baseUv);
    float2 cam = (uExtra.y > 0.5) ? (clamp(uPan.zw - 0.5, -0.5, 0.5) * 0.018) : float2(sin(t * 0.20) * 0.004, 0.0);
    float2 sceneUv = clamp(baseUv - cam * 0.28, float2(0.002, 0.002), float2(0.998, 0.998));

    float3 art = pow(max(tSceneArt.SampleGrad(sClamp, sceneUv, artDx, artDy).rgb, 0.0), 2.2);
    float4 mask = tSceneMask.SampleLevel(sClamp, sceneUv, 0.0);
    if (isViolet) {
        art = lerp(art, art * float3(0.86, 0.78, 1.24), 0.42);
    }

    float horizon = 0.635;
    float deckY = 0.604;
    float3 col = art;

    // 0. Blend luminous volumetric Shinkai Cumulus Clouds into open sky (`mask.b`) — stays cleanly behind Fuji/viaduct!
    if (mask.b > 0.02 && sceneUv.y < horizon) {
        float4 skyCld = evalShinkaiCumulus(sceneUv, t, isViolet);
        col = lerp(col, skyCld.rgb, skyCld.a * mask.b);
    }

    // 1. 4K Perspective-Projected Normal-Mapped Ocean Waves (`sceneUv.y > horizon`, flowing around viaduct piers!)
    if (sceneUv.y > horizon && mask.r < 0.5) {
        float wy = max(sceneUv.y - horizon, 0.003);
        float zPersp = 0.16 / wy; // True 3D perspective sea plane!
        float wx = (sceneUv.x - 0.5) * aspect * zPersp;

        // Horizontal perspective Gerstner swells + natural ocean chop + live GPU cursor wavelets
        float w1 = sin(zPersp * 11.5 - t * 2.2 + sin(wx * 1.6 + t * 0.4) * 1.4);
        float w2 = sin(zPersp * 18.0 - t * 2.9 + wx * 2.1 + 1.3);
        float w3 = cos(zPersp * 28.0 - t * 3.7 - wx * 3.4);
        float w4 = fbm(float2(wx * 2.6 - t * 0.40, zPersp * 5.2 + t * 0.35)) - 0.5;
        float2 px = 1.0 / uSimRes.xy;
        float hL = tSimA.Sample(sClamp, uv - float2(px.x, 0.0)).x;
        float hR = tSimA.Sample(sClamp, uv + float2(px.x, 0.0)).x;
        float hU = tSimA.Sample(sClamp, uv - float2(0.0, px.y)).x;
        float hD = tSimA.Sample(sClamp, uv + float2(0.0, px.y)).x;

        float2 nWave = float2(
            (w4 * 0.85 + w2 * 0.25) * 0.019 + (hL - hR) * 0.055,
            (w1 * 0.48 + w3 * 0.26 + w4 * 0.40) * 0.024 + (hU - hD) * 0.065
        );
        float2 refUv = clamp(float2(sceneUv.x + nWave.x, horizon - wy * 0.88 + nWave.y), float2(0.003, 0.003), float2(0.997, horizon - 0.004));
        float3 skyRef = pow(max(tSceneArt.SampleGrad(sClamp, refUv, artDx, artDy).rgb, 0.0), 2.2);
        if (isViolet) skyRef = lerp(skyRef, skyRef * float3(0.86, 0.78, 1.24), 0.42);
        float4 refCld = evalShinkaiCumulus(refUv, t, isViolet);
        skyRef = lerp(skyRef, refCld.rgb, refCld.a * 0.85);

        float3 deepTrough = isViolet ? float3(0.014, 0.020, 0.068) : float3(0.018, 0.032, 0.082);
        float fresnel = pow(saturate(1.0 - wy * 2.2), 2.8);
        col = lerp(deepTrough, skyRef, 0.22 + 0.68 * fresnel);

        // Shimmering horizontal glitter facets dancing down the solar reflection lane
        float sunDx = (sceneUv.x - 0.58) + nWave.x * 2.6;
        float glint = pow(saturate(0.5 + 0.5 * (w1 * 0.45 + w3 * 0.45 + w4 * 0.35)), 6.0);
        float sunGlitter = exp(-sunDx * sunDx * (36.0 + wy * 30.0)) * glint;
        col += (isViolet ? float3(1.0, 0.72, 0.58) : float3(1.0, 0.86, 0.46)) * sunGlitter * 1.15 * (1.0 + uAudio.z * 0.45);

        // Delicate white coastal surf foam lapping gently around the base of the 18 stone viaduct piers (`sceneUv.y ≈ 0.676`)!
        float pierCell = abs(frac(sceneUv.x * 18.0) - 0.5);
        float nearPier = exp(-pow((sceneUv.y - 0.676) * 140.0, 2.0)) * smoothstep(0.22, 0.04, pierCell);
        float surf = nearPier * (0.55 + 0.45 * sin(t * 2.6 + sceneUv.x * 40.0));
        col = lerp(col, float3(0.96, 0.88, 0.82), saturate(surf * 0.62));

        // Warm golden reflection of the moving coastal train's cabin windows on the water!
        float4 trRef = evalCoastalTrain(float2(sceneUv.x + nWave.x * 0.6, deckY - (sceneUv.y - 0.672) * 0.82), deckY, t, isViolet, uAudio.y);
        if (trRef.a > 0.2) {
            col += trRef.rgb * 0.34 * smoothstep(0.79, 0.67, sceneUv.y);
        }
    }

    // 2. Detailed 4-Car Coastal Commuter Train + Headlight Beam + Pantograph Spark!
    float4 tr = evalCoastalTrain(sceneUv, deckY, t, isViolet, uAudio.y);
    if (tr.a > 0.02) {
        col = lerp(col, tr.rgb, tr.a);
    }
    // Forward warm headlight cone ahead of lead car (`cycle == 0.68`)
    float leadX = frac(t * 0.062 + 0.68) / 0.52;
    for (int k = -1; k <= 1; k++) {
        float noseX = leadX + (float)k / 0.52;
        float dx = sceneUv.x - noseX;
        float dy = sceneUv.y - (deckY - 0.024);
        if (dx > 0.0 && dx < 0.16) {
            float cone = exp(-pow(dy / (0.008 + dx * 0.22), 2.0)) * exp(-dx * 16.0);
            col += float3(1.0, 0.88, 0.58) * cone * 0.42;
        }
    }

    // 3. Viaduct-Mounted Tapered Steel Lattice Catenary Gantries & Sagging Contact Wires
    //    (Anchored cleanly to `deckY` — NEVER slicing down through the bottom ocean!)
    float mastTop = deckY - 0.138;
    float catY = deckY - 0.110;
    if (sceneUv.y >= mastTop && sceneUv.y <= deckY + 0.004) {
        float span = frac(sceneUv.x * 6.0);
        float mastD = abs(span - 0.5);
        // Steel lattice H-mast with diagonal truss cross-bracing
        float mast = (1.0 - smoothstep(0.008, 0.012, mastD));
        float truss = step(abs(sin((sceneUv.y - mastTop) * 260.0) * 0.006 - (span - 0.5)), 0.002) * step(mastD, 0.009);
        // Cantilevered horizontal registration bracket & ceramic insulators at `catY`
        float arm = (1.0 - smoothstep(0.0018, 0.0035, abs(sceneUv.y - (mastTop + 0.016)))) * step(span, 0.56) * step(0.44, span);
        // Dual catenary messenger (curved sag) + level contact wire!
        float sagY = (mastTop + 0.018) + sin(span * PI) * 0.010;
        float pxY = 1.2 / max(uResTime.y, 720.0);
        float wireMess = 1.0 - smoothstep(pxY * 0.6, pxY * 1.6, abs(sceneUv.y - sagY));
        float wireCont = 1.0 - smoothstep(pxY * 0.6, pxY * 1.6, abs(sceneUv.y - catY));
        float dropper = (1.0 - smoothstep(0.002, 0.004, abs(frac(span * 5.0) - 0.5))) * step(sagY, sceneUv.y) * step(sceneUv.y, catY);

        float steelMask = saturate(max(mast * 0.92, max(arm * 0.88, max(wireMess * 0.62, max(wireCont * 0.68, (truss + dropper) * 0.45)))));
        col = lerp(col, float3(0.08, 0.06, 0.12), steelMask);

        // Tiny glowing emerald railway block-signal lamp on every 3rd gantry!
        if (fmod(floor(sceneUv.x * 6.0), 3.0) < 0.5) {
            float dSig = length((sceneUv - float2((floor(sceneUv.x * 6.0) + 0.515) / 6.0, deckY - 0.052)) * float2(aspect, 1.0));
            col += float3(0.22, 0.98, 0.66) * exp(-dSig * dSig * 65000.0) * 1.1;
        }
    }

    return float4(finalizeArtColor(col, inp.pos.xy), 1.0);
}
"#;

// ============================================================================
// 14. STORYBOOK TREEHOUSE (HD Painterly Forest + Glowing Hot-Air Balloons + Chimney Smoke + Fireflies)
// ============================================================================
const HLSL_STORYBOOK_TREEHOUSE: &str = r#"
float4 PSSimA(PSIn inp) : SV_TARGET { return float4(0.0, 0.0, 0.0, 0.0); }

float4 PSDisplay(PSIn inp) : SV_TARGET {
    float2 uv = inp.uv;
    float aspect = uResTime.x / max(uResTime.y, 1.0);
    float t = uResTime.z * max(uSimRes.z, 0.25);
    bool isDawn = (uSimRes.w > 0.5);

    float2 baseUv = sceneCoverUv(uv, 0.962);
    float2 artDx = ddx(baseUv);
    float2 artDy = ddy(baseUv);
    float depth = sampleSmoothMask(baseUv).r;

    float2 cam = (uExtra.y > 0.5) ? (clamp(uPan.zw - 0.5, -0.5, 0.5) * 0.016) : float2(sin(t * 0.24) * 0.005, 0.0);
    float2 parUv = clamp(baseUv - cam * (depth - 0.35), float2(0.002, 0.002), float2(0.998, 0.998));

    float3 col = pow(max(tSceneArt.SampleGrad(sClamp, parUv, artDx, artDy).rgb, 0.0), 2.2);
    float4 mask = tSceneMask.SampleLevel(sClamp, parUv, 0.0);
    if (isDawn) {
        col = lerp(col, col * float3(1.18, 1.08, 1.02) + float3(0.04, 0.025, 0.04), 0.52);
    }

    // Warm sunlit golden forest god-rays streaming through the valley gap
    float rayX = (uv.x - 0.48) * aspect - uv.y * 0.25 - cam.x * 0.35;
    float sunRay = pow(0.5 + 0.5 * sin(rayX * 11.0 + t * 0.15), 2.4) * (1.0 - depth * 0.72) * smoothstep(0.85, 0.15, uv.y);
    col += float3(1.0, 0.78, 0.44) * sunRay * 0.16;

    // Gentle curling chimney smoke rising above both cottages
    float2 p = uv * float2(aspect, 1.0);
    float2 chim[2] = { float2(0.245 * aspect, 0.36), float2(0.815 * aspect, 0.29) };
    for (int ci = 0; ci < 2; ci++) {
        float2 sp = p - (chim[ci] - cam * 0.5);
        if (sp.y < 0.0 && sp.y > -0.28 && abs(sp.x) < 0.12) {
            float rise = -sp.y / 0.28;
            float sway = sin(rise * 7.0 - t * 1.4 + (float)ci * 2.0) * (0.01 + rise * 0.035);
            float wisp = exp(-pow((sp.x - sway) / (0.015 + rise * 0.042), 2.0)) * fbm(sp * 16.0 + float2(0.0, t * 0.7));
            col = lerp(col, float3(0.86, 0.80, 0.78), wisp * (1.0 - rise) * 0.38);
        }
    }

    // Warm breathing cottage window glow
    col += float3(1.0, 0.74, 0.28) * mask.g * (0.20 + 0.12 * sin(t * 2.1) + uAudio.x * 0.32);

    // 2 detailed striped Hot-Air Balloons with pulsing glowing interior burner flame!
    for (int bi = 0; bi < 2; bi++) {
        float fi = (float)bi;
        float bx = frac(0.36 + fi * 0.24 + t * (0.011 + fi * 0.004)) * aspect;
        float by = 0.20 + fi * 0.09 + sin(t * (0.85 + fi * 0.3) + fi * 2.0) * 0.018;
        float sc = (bi == 0) ? 0.052 : 0.034;
        float2 bq = (p - float2(bx, by) + cam * 0.32) / sc;
        float dBal = length(float2(bq.x * 1.12, bq.y * 0.90 + bq.x * bq.x * 0.09));
        if (dBal < 1.02 && depth < 0.55) {
            float mBal = 1.0 - smoothstep(0.92, 1.02, dBal);
            float stripe = step(0.0, sin(bq.x * 9.5));
            float3 bCol = lerp(bi == 0 ? float3(0.92, 0.32, 0.26) : float3(0.28, 0.68, 0.88), float3(1.0, 0.90, 0.68), stripe);
            float burner = exp(-length(bq - float2(0.0, 0.85)) * 2.4) * (0.65 + 0.35 * sin(t * 4.5 + fi * 3.0));
            bCol = bCol * (0.62 + 0.44 * saturate(-bq.x * 0.6 - bq.y * 0.5 + 0.5)) + float3(1.0, 0.62, 0.18) * burner * 0.85;
            col = lerp(col, bCol, mBal);
        }
        float2 kq = (p - float2(bx, by + sc * 1.30) + cam * 0.32) / (sc * 0.24);
        if (abs(kq.x) < 1.0 && abs(kq.y) < 0.85 && depth < 0.55) col = float3(0.30, 0.17, 0.09);
    }

    // 26 playful golden fireflies scattering smoothly around cursor!
    float2 m = uMouse.xy * float2(aspect, 1.0);
    for (int fi = 0; fi < 26; fi++) {
        float id = (float)fi;
        float2 baseF = float2(
            frac(hash12(float2(id, 1.3)) + sin(t * 0.24 + id) * 0.08) * aspect,
            0.22 + frac(hash12(float2(id, 4.7)) + cos(t * 0.29 + id * 1.7) * 0.07) * 0.72
        );
        float2 away = baseF - m;
        float dM = length(away);
        baseF += (away / max(dM, 0.04)) * exp(-dM * dM * 16.0) * 0.12 * uMouseVel.z * uExtra.y;
        float d = length(p - baseF);
        float blink = 0.32 + 0.68 * pow(0.5 + 0.5 * sin(t * (2.2 + frac(id * 0.37) * 2.2) + id * 5.0), 2.0);
        col += float3(1.0, 0.86, 0.34) * (exp(-d * d * 5600.0) * 1.3 + exp(-d * d * 420.0) * 0.28) * blink * (1.0 + uAudio.z * 0.5);
    }

    return float4(finalizeArtColor(col, inp.pos.xy), 1.0);
}
"#;
