package com.lagradost.cloudstream3.ui.glass

import android.content.Context
import android.graphics.Canvas
import android.graphics.Outline
import android.graphics.RenderEffect
import android.graphics.RenderNode
import android.graphics.RuntimeShader
import android.graphics.Shader
import android.os.Build
import android.view.View
import android.view.ViewOutlineProvider
import android.view.ViewTreeObserver
import androidx.annotation.RequiresApi
import kotlin.math.min

/**
 * Renders a real-time optical Liquid Glass backdrop behind a floating capsule or orb by
 * recording the sibling content [sourceView] into a GPU [RenderNode] (zero bitmap copies,
 * zero hardware-bitmap errors) and applying an AGSL SDF refraction + double-rim shader on
 * Android 13+ (or blur [RenderEffect] on Android 12).
 */
class LiveRefractiveGlassBackdropView(context: Context) : View(context) {
    private var sourceView: View? = null
    private var isCapturing = false
    private var isRegistered = false
    private var cornerRadiusPx: Float = -1f
    private var blurPx: Float = 14f
    private var refractionPx: Float = 38f
    private var frostAlpha: Float = 0.08f
    private var lastInvalidateNs: Long = 0L

    private val captureNode: RenderNode? =
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) RenderNode("StreamAnyLiquidBackdrop") else null

    private val runtimeShader: RuntimeShader? =
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
            runCatching { RuntimeShader(LIQUID_GLASS_AGSL) }.getOrNull()
        } else {
            null
        }

    private val sourceLoc = IntArray(2)
    private val selfLoc = IntArray(2)

    private val preDrawListener = ViewTreeObserver.OnPreDrawListener {
        if (isShown && width > 0 && height > 0 && !isCapturing) {
            val now = System.nanoTime()
            if (now - lastInvalidateNs >= 16_000_000L) {
                lastInvalidateNs = now
                postInvalidateOnAnimation()
            }
        }
        true
    }

    init {
        setWillNotDraw(false)
        clipToOutline = true
        outlineProvider = object : ViewOutlineProvider() {
            override fun getOutline(view: View, outline: Outline) {
                val r = resolvedCornerRadius(view.width.toFloat(), view.height.toFloat())
                outline.setRoundRect(0, 0, view.width, view.height, r)
            }
        }
    }

    fun configure(
        source: View?,
        blurPx: Float,
        refractionPx: Float,
        frostAlpha: Float,
        cornerRadiusPx: Float = -1f,
    ) {
        this.blurPx = blurPx
        this.refractionPx = refractionPx
        this.frostAlpha = frostAlpha
        if (this.cornerRadiusPx != cornerRadiusPx) {
            this.cornerRadiusPx = cornerRadiusPx
            invalidateOutline()
        }
        if (this.sourceView !== source) {
            detachSourceListener()
            this.sourceView = source
            attachSourceListener()
        }
        invalidate()
    }

    private fun attachSourceListener() {
        val v = sourceView ?: return
        if (!isAttachedToWindow || isRegistered) return
        val vto = v.viewTreeObserver
        if (vto.isAlive) {
            vto.addOnPreDrawListener(preDrawListener)
            isRegistered = true
        }
    }

    private fun detachSourceListener() {
        if (!isRegistered) return
        val v = sourceView
        if (v != null) {
            val vto = v.viewTreeObserver
            if (vto.isAlive) {
                vto.removeOnPreDrawListener(preDrawListener)
            }
        }
        isRegistered = false
    }

    override fun onAttachedToWindow() {
        super.onAttachedToWindow()
        attachSourceListener()
    }

    override fun onDetachedFromWindow() {
        detachSourceListener()
        captureNode?.discardDisplayList()
        super.onDetachedFromWindow()
    }

    override fun onSizeChanged(w: Int, h: Int, oldw: Int, oldh: Int) {
        super.onSizeChanged(w, h, oldw, oldh)
        invalidateOutline()
    }

    private fun resolvedCornerRadius(w: Float, h: Float): Float {
        val halfMin = min(w, h) * 0.5f
        return if (cornerRadiusPx < 0f) halfMin else min(cornerRadiusPx, halfMin)
    }

    override fun onDraw(canvas: Canvas) {
        val src = sourceView ?: return
        val w = width
        val h = height
        if (w <= 0 || h <= 0 || src.width <= 0 || src.height <= 0) return
        if (isCapturing) return
        if (!canvas.isHardwareAccelerated) return
        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.Q) return
        val node = captureNode ?: return

        isCapturing = true
        try {
            src.getLocationInWindow(sourceLoc)
            getLocationInWindow(selfLoc)
            val dx = (sourceLoc[0] - selfLoc[0]).toFloat()
            val dy = (sourceLoc[1] - selfLoc[1]).toFloat()

            node.setPosition(0, 0, w, h)
            val rec = node.beginRecording(w, h)
            try {
                rec.translate(dx, dy)
                src.draw(rec)
            } finally {
                node.endRecording()
            }

            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU && runtimeShader != null) {
                applyLiquidShader(node, w.toFloat(), h.toFloat(), runtimeShader)
            } else if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) {
                node.setRenderEffect(
                    if (blurPx > 0.5f) {
                        RenderEffect.createBlurEffect(blurPx, blurPx, Shader.TileMode.CLAMP)
                    } else {
                        null
                    }
                )
            }

            canvas.drawRenderNode(node)
        } catch (_: Throwable) {
            // Leave transparent so the Compose double-rim glass fallback remains cleanly visible.
        } finally {
            isCapturing = false
        }
    }

    @RequiresApi(Build.VERSION_CODES.TIRAMISU)
    private fun applyLiquidShader(
        node: RenderNode,
        w: Float,
        h: Float,
        shader: RuntimeShader,
    ) {
        val r = resolvedCornerRadius(w, h)
        shader.setFloatUniform("resolution", w, h)
        shader.setFloatUniform("cornerRadius", r)
        shader.setFloatUniform("blurRadius", blurPx)
        shader.setFloatUniform("refractionPx", refractionPx)
        shader.setFloatUniform("frostAlpha", frostAlpha)
        node.setRenderEffect(RenderEffect.createRuntimeShaderEffect(shader, "backdrop"))
    }

    companion object {
        // Colorless optical Liquid Glass shader matching thick curved lens optics:
        // - Exact rounded-capsule SDF with smooth rim curvature
        // - Strong edge lensing distortion warping live pixels around curved ends & lip
        // - Subtle RGB chromatic dispersion near the thick curved bevel
        // - Razor-clear curved rim transitioning to soft frosted center for legible white text
        // - Total-internal-reflection dark inner band + crisp pure-white outer specular rim
        // - Broad translucent white upper dome sheen + bottom lip light bounce
        private const val LIQUID_GLASS_AGSL = """
            uniform shader backdrop;
            uniform float2 resolution;
            uniform float cornerRadius;
            uniform float blurRadius;
            uniform float refractionPx;
            uniform float frostAlpha;

            float sdRoundedBox(float2 p, float2 b, float r) {
                float2 q = abs(p) - b + float2(r);
                return length(max(q, float2(0.0))) + min(max(q.x, q.y), 0.0) - r;
            }

            float2 sdGrad(float2 p, float2 b, float r) {
                float e = 1.5;
                float dx = sdRoundedBox(p + float2(e, 0.0), b, r) - sdRoundedBox(p - float2(e, 0.0), b, r);
                float dy = sdRoundedBox(p + float2(0.0, e), b, r) - sdRoundedBox(p - float2(0.0, e), b, r);
                float2 g = float2(dx, dy);
                float len = max(length(g), 0.0001);
                return g / len;
            }

            half3 sampleSoft(float2 uv, float radius) {
                if (radius < 0.5) {
                    return backdrop.eval(clamp(uv, float2(1.0), resolution - float2(1.0))).rgb;
                }
                float2 lo = float2(1.0);
                float2 hi = resolution - float2(1.0);
                half3 c = backdrop.eval(clamp(uv, lo, hi)).rgb * 0.24;
                float r1 = radius * 0.55;
                float r2 = radius;
                c += backdrop.eval(clamp(uv + float2( r1,  0.0), lo, hi)).rgb * 0.12;
                c += backdrop.eval(clamp(uv + float2(-r1,  0.0), lo, hi)).rgb * 0.12;
                c += backdrop.eval(clamp(uv + float2( 0.0,  r1), lo, hi)).rgb * 0.12;
                c += backdrop.eval(clamp(uv + float2( 0.0, -r1), lo, hi)).rgb * 0.12;
                c += backdrop.eval(clamp(uv + float2( r2,  r2) * 0.707, lo, hi)).rgb * 0.07;
                c += backdrop.eval(clamp(uv + float2(-r2,  r2) * 0.707, lo, hi)).rgb * 0.07;
                c += backdrop.eval(clamp(uv + float2( r2, -r2) * 0.707, lo, hi)).rgb * 0.07;
                c += backdrop.eval(clamp(uv + float2(-r2, -r2) * 0.707, lo, hi)).rgb * 0.07;
                return c;
            }

            half4 main(float2 fragCoord) {
                float2 halfSize = resolution * 0.5;
                float2 p = fragCoord - halfSize;
                float r = min(cornerRadius, min(halfSize.x, halfSize.y));
                float d = sdRoundedBox(p, halfSize, r);

                if (d > 1.0) {
                    return half4(0.0);
                }

                float inside = max(-d, 0.0);
                float bandWidth = max(min(r * 0.85, resolution.y * 0.44), 12.0);
                float t = clamp(1.0 - inside / bandWidth, 0.0, 1.0);
                // Cubic curvature concentrates optical magnification & warping in the thick glass lip.
                float lensCurve = t * t * t;
                float2 n = sdGrad(p, halfSize, r);

                float shift = refractionPx * lensCurve;
                float2 baseUv = fragCoord - n * shift;

                // Subtle RGB chromatic dispersion along the thick curved glass edge.
                float ca = 2.6 * lensCurve;
                float2 uvR = baseUv - n * ca;
                float2 uvB = baseUv + n * ca;

                // Clear warped glass rim -> soft frosted interior behind icons/text.
                float localBlur = blurRadius * smoothstep(0.0, bandWidth * 0.65, inside);

                half3 col = sampleSoft(baseUv, localBlur);
                half rChan = backdrop.eval(clamp(uvR, float2(1.0), resolution - float2(1.0))).r;
                half bChan = backdrop.eval(clamp(uvB, float2(1.0), resolution - float2(1.0))).b;
                float caMix = 0.42 * lensCurve;
                col.r = mix(col.r, rChan, caMix);
                col.b = mix(col.b, bChan, caMix);

                // Slight luminance boost inside pure clear glass (no color tint!).
                col = clamp(col * 1.04 + half3(frostAlpha), half3(0.0), half3(1.0));

                // Upper curved dome white specular sheen.
                float ny = fragCoord.y / max(resolution.y, 1.0);
                float dome = pow(clamp(1.0 - ny * 2.15, 0.0, 1.0), 1.8) * 0.34;
                float sideGlow = pow(clamp(t, 0.0, 1.0), 2.2) * 0.14;
                col += half3(dome + sideGlow);

                // Total-internal-reflection dark thickness ring right inside the outer lip.
                float innerDarkBand = smoothstep(1.2, 4.5, inside) * (1.0 - smoothstep(4.5, 13.5, inside));
                float bottomWeight = 0.45 + 0.55 * smoothstep(0.25, 1.0, ny);
                col *= (1.0 - 0.34 * innerDarkBand * bottomWeight);

                // Crisp pure-white outer specular rim (brightest top crest & bottom reflection).
                float outerWhiteRim = 1.0 - smoothstep(0.0, 3.0, inside);
                float directionalRim = 0.55 + 0.45 * abs(n.y);
                col = mix(col, half3(1.0), clamp(outerWhiteRim * 0.90 * directionalRim, 0.0, 0.92));

                // Soft bright caustic line catching light inside the bottom lip.
                float bottomArc = smoothstep(0.62, 1.0, ny) * smoothstep(2.0, 4.2, inside) * (1.0 - smoothstep(4.2, 7.5, inside));
                col += half3(bottomArc * 0.24);

                float alpha = smoothstep(1.0, -1.0, d);
                return half4(clamp(col, half3(0.0), half3(1.0)) * alpha, alpha);
            }
        """
    }
}
