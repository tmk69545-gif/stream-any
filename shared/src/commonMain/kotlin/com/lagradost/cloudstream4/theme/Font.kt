package com.lagradost.cloudstream4.theme

import androidx.compose.material3.Typography
import androidx.compose.runtime.Composable
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.em
import com.lagradost.cloudstream4.generated.resources.Res
import com.lagradost.cloudstream4.generated.resources.productsans_black
import com.lagradost.cloudstream4.generated.resources.productsans_blackitalic
import com.lagradost.cloudstream4.generated.resources.productsans_bold
import com.lagradost.cloudstream4.generated.resources.productsans_bolditalic
import com.lagradost.cloudstream4.generated.resources.productsans_italic
import com.lagradost.cloudstream4.generated.resources.productsans_light
import com.lagradost.cloudstream4.generated.resources.productsans_lightitalic
import com.lagradost.cloudstream4.generated.resources.productsans_medium
import com.lagradost.cloudstream4.generated.resources.productsans_mediumitalic
import com.lagradost.cloudstream4.generated.resources.productsans_regular
import com.lagradost.cloudstream4.generated.resources.productsans_thin
import com.lagradost.cloudstream4.generated.resources.productsans_thinitalic
import org.jetbrains.compose.resources.Font

object AppFont {
    // Apple HIG Typography: avoid Ultralight/Thin/Light weights; prefer Regular, Medium, Semibold, Bold.
    val googleSans @Composable get() = FontFamily(
        Font(Res.font.productsans_regular, weight = FontWeight.W100, style = FontStyle.Normal),
        Font(Res.font.productsans_italic, weight = FontWeight.W100, style = FontStyle.Italic),

        Font(Res.font.productsans_regular, weight = FontWeight.W300, style = FontStyle.Normal),
        Font(Res.font.productsans_italic, weight = FontWeight.W300, style = FontStyle.Italic),

        Font(Res.font.productsans_regular, weight = FontWeight.W400, style = FontStyle.Normal),
        Font(Res.font.productsans_italic, weight = FontWeight.W400, style = FontStyle.Italic),

        Font(Res.font.productsans_medium, weight = FontWeight.W500, style = FontStyle.Normal),
        Font(Res.font.productsans_mediumitalic, weight = FontWeight.W500, style = FontStyle.Italic),

        Font(Res.font.productsans_medium, weight = FontWeight.W600, style = FontStyle.Normal),
        Font(Res.font.productsans_mediumitalic, weight = FontWeight.W600, style = FontStyle.Italic),

        Font(Res.font.productsans_bold, weight = FontWeight.W700, style = FontStyle.Normal),
        Font(Res.font.productsans_bolditalic, weight = FontWeight.W700, style = FontStyle.Italic),

        Font(Res.font.productsans_black, weight = FontWeight.W900, style = FontStyle.Normal),
        Font(Res.font.productsans_blackitalic, weight = FontWeight.W900, style = FontStyle.Italic))

    private val defaultTypography = androidx.compose.material3.Typography()
    val typography @Composable get() =
        googleSans.let { fontFamily ->
            val lineHeight = 1.28.em
            Typography(
                displayLarge = defaultTypography.displayLarge.copy(fontFamily = fontFamily, fontWeight = FontWeight.Bold, lineHeight = lineHeight, letterSpacing = (-0.02).em),
                displayMedium = defaultTypography.displayMedium.copy(fontFamily = fontFamily, fontWeight = FontWeight.Bold, lineHeight = lineHeight, letterSpacing = (-0.018).em),
                displaySmall = defaultTypography.displaySmall.copy(fontFamily = fontFamily, fontWeight = FontWeight.SemiBold, lineHeight = lineHeight, letterSpacing = (-0.015).em),

                headlineLarge = defaultTypography.headlineLarge.copy(fontFamily = fontFamily, fontWeight = FontWeight.Bold, lineHeight = lineHeight, letterSpacing = (-0.016).em),
                headlineMedium = defaultTypography.headlineMedium.copy(fontFamily = fontFamily, fontWeight = FontWeight.SemiBold, lineHeight = lineHeight, letterSpacing = (-0.014).em),
                headlineSmall = defaultTypography.headlineSmall.copy(fontFamily = fontFamily, fontWeight = FontWeight.SemiBold, lineHeight = lineHeight, letterSpacing = (-0.012).em),

                titleLarge = defaultTypography.titleLarge.copy(fontFamily = fontFamily, fontWeight = FontWeight.SemiBold, lineHeight = lineHeight, letterSpacing = (-0.01).em),
                titleMedium = defaultTypography.titleMedium.copy(fontFamily = fontFamily, fontWeight = FontWeight.SemiBold, lineHeight = lineHeight, letterSpacing = (-0.008).em),
                titleSmall = defaultTypography.titleSmall.copy(fontFamily = fontFamily, fontWeight = FontWeight.Medium, lineHeight = lineHeight),

                bodyLarge = defaultTypography.bodyLarge.copy(fontFamily = fontFamily, fontWeight = FontWeight.Normal, lineHeight = lineHeight, letterSpacing = (-0.008).em),
                bodyMedium = defaultTypography.bodyMedium.copy(fontFamily = fontFamily, fontWeight = FontWeight.Normal, lineHeight = lineHeight),
                bodySmall = defaultTypography.bodySmall.copy(fontFamily = fontFamily, fontWeight = FontWeight.Normal, lineHeight = lineHeight),

                labelLarge = defaultTypography.labelLarge.copy(fontFamily = fontFamily, fontWeight = FontWeight.Medium, lineHeight = lineHeight),
                labelMedium = defaultTypography.labelMedium.copy(fontFamily = fontFamily, fontWeight = FontWeight.Medium, lineHeight = lineHeight),
                labelSmall = defaultTypography.labelSmall.copy(fontFamily = fontFamily, fontWeight = FontWeight.Medium, lineHeight = lineHeight)
            )
        }
}

