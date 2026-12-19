package com.lagradost.cloudstream3.ui.support

import android.content.Intent
import android.graphics.Bitmap
import android.os.Build
import android.view.WindowManager
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.SideEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.graphics.luminance
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalView
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.ui.window.Dialog
import androidx.compose.ui.window.DialogProperties
import androidx.compose.ui.window.DialogWindowProvider
import androidx.core.net.toUri
import com.lagradost.cloudstream3.CloudStreamApp.Companion.getKey
import com.lagradost.cloudstream3.CloudStreamApp.Companion.setKey
import com.lagradost.cloudstream3.CommonActivity.showToast
import com.lagradost.cloudstream3.R
import com.lagradost.cloudstream3.utils.UIHelper.clipboardHelper
import com.lagradost.cloudstream3.utils.txt
import com.lagradost.cloudstream4.compose.BlackButton
import com.lagradost.cloudstream4.compose.WhiteButton
import com.lagradost.cloudstream4.compose.liquidDialogContainerColor
import com.lagradost.cloudstream4.compose.liquidGlass
import com.lagradost.cloudstream4.compose.liquidGlassPress
import com.lagradost.cloudstream4.compose.liquidGlassRimBrush
import com.lagradost.cloudstream4.compose.liquidGlassSheenBrush
import com.lagradost.cloudstream4.compose.liquidGlassSurface
import qrcode.QRCode

const val SUPPORT_UPI_ID = "8271390895@ybl"
const val SUPPORT_PAYEE_NAME = "Stream Any"
const val SUPPORT_POPUP_SEEN_KEY = "streamany_support_popup_shown_v1"

fun buildUpiPaymentUri(amountInr: Int? = null): String {
    val base = "upi://pay?pa=$SUPPORT_UPI_ID&pn=Stream%20Any&tn=Support%20Stream%20Any&cu=INR"
    return if (amountInr != null && amountInr > 0) {
        "$base&am=$amountInr"
    } else {
        base
    }
}

fun generateUpiQrBitmap(upiUri: String): ImageBitmap? {
    return try {
        val raw = QRCode.ofRoundedSquares()
            .withColor(0xFF0A0F1E.toInt())
            .withBackgroundColor(0xFFFFFFFF.toInt())
            .withSize(18)
            .build(upiUri)
            .render()
            .nativeImage() as? Bitmap
        raw?.asImageBitmap()
    } catch (_: Throwable) {
        null
    }
}

object SupportPopupController {
    var isVisible by mutableStateOf(false)
        private set

    fun show() {
        isVisible = true
    }

    fun dismiss() {
        isVisible = false
    }

    fun maybeShowFirstLaunch() {
        val alreadyShown = getKey<Boolean>(SUPPORT_POPUP_SEEN_KEY) ?: false
        if (!alreadyShown) {
            setKey(SUPPORT_POPUP_SEEN_KEY, true)
            isVisible = true
        }
    }
}

@Composable
fun SupportDialogOverlay() {
    if (SupportPopupController.isVisible) {
        SupportPopupDialog(onDismiss = { SupportPopupController.dismiss() })
    }
}

@OptIn(ExperimentalLayoutApi::class)
@Composable
fun SupportPopupDialog(onDismiss: () -> Unit) {
    val context = LocalContext.current
    val isLight = MaterialTheme.colorScheme.background.luminance() > 0.5f
    val accentColor = MaterialTheme.colorScheme.primary
    var selectedAmount by remember { mutableStateOf<Int?>(null) }
    var copied by remember { mutableStateOf(false) }

    val upiUri = remember(selectedAmount) { buildUpiPaymentUri(selectedAmount) }
    val qrBitmap = remember(upiUri) { generateUpiQrBitmap(upiUri) }
    val tipOptions = listOf<Int?>(null, 50, 100, 250, 500)

    Dialog(
        onDismissRequest = onDismiss,
        properties = DialogProperties(usePlatformDefaultWidth = false),
    ) {
        val dialogWindow = (LocalView.current.parent as? DialogWindowProvider)?.window
        SideEffect {
            if (dialogWindow != null && Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) {
                try {
                    dialogWindow.addFlags(WindowManager.LayoutParams.FLAG_BLUR_BEHIND)
                    dialogWindow.attributes = dialogWindow.attributes.apply {
                        blurBehindRadius = 30
                    }
                    dialogWindow.setBackgroundBlurRadius(56)
                } catch (_: Throwable) {
                }
            }
        }

        val cardShape = RoundedCornerShape(28.dp)
        val containerFill = liquidDialogContainerColor()
        val rimBrush = liquidGlassRimBrush(isLight = isLight)
        val sheenBrush = liquidGlassSheenBrush(isLight = isLight)

        Box(
            modifier = Modifier
                .padding(horizontal = 20.dp, vertical = 24.dp)
                .widthIn(max = 400.dp)
                .fillMaxWidth()
                .clip(cardShape)
                .background(containerFill, cardShape)
                .background(
                    Brush.radialGradient(
                        colors = listOf(
                            accentColor.copy(alpha = if (isLight) 0.14f else 0.24f),
                            Color.Transparent,
                        ),
                        center = Offset(220f, 90f),
                        radius = 520f,
                    ),
                    cardShape,
                )
                .background(sheenBrush, cardShape)
                .border(1.dp, rimBrush, cardShape)
                .verticalScroll(rememberScrollState())
                .padding(horizontal = 20.dp, vertical = 22.dp),
        ) {
            Column(
                modifier = Modifier.fillMaxWidth(),
                horizontalAlignment = Alignment.CenterHorizontally,
            ) {
                Row(
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.Center,
                ) {
                    Box(
                        modifier = Modifier
                            .size(44.dp)
                            .liquidGlassSurface(
                                shape = CircleShape,
                                tintColor = accentColor.copy(alpha = 0.18f),
                            ),
                        contentAlignment = Alignment.Center,
                    ) {
                        Image(
                            painter = painterResource(R.drawable.stream_any_logo),
                            contentDescription = null,
                            modifier = Modifier
                                .size(34.dp)
                                .clip(CircleShape),
                        )
                    }
                    Spacer(modifier = Modifier.width(12.dp))
                    Column {
                        Text(
                            text = stringResource(R.string.support_stream_any),
                            style = MaterialTheme.typography.titleLarge.copy(fontWeight = FontWeight.Bold),
                            color = MaterialTheme.colorScheme.onBackground,
                        )
                        Text(
                            text = "Stream Any • UPI Donate",
                            style = MaterialTheme.typography.labelMedium,
                            color = accentColor,
                        )
                    }
                }

                Spacer(modifier = Modifier.height(10.dp))

                Text(
                    text = stringResource(R.string.support_stream_any_desc),
                    style = MaterialTheme.typography.bodyMedium,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                    textAlign = TextAlign.Center,
                )

                Spacer(modifier = Modifier.height(14.dp))

                FlowRow(
                    horizontalArrangement = Arrangement.spacedBy(8.dp, Alignment.CenterHorizontally),
                    verticalArrangement = Arrangement.spacedBy(8.dp),
                    modifier = Modifier.fillMaxWidth(),
                ) {
                    tipOptions.forEach { amount ->
                        val selected = selectedAmount == amount
                        val chipInteraction = remember(amount) { MutableInteractionSource() }
                        val chipLabel = if (amount == null) {
                            stringResource(R.string.support_amount_any)
                        } else {
                            "₹$amount"
                        }
                        Box(
                            modifier = Modifier
                                .liquidGlassPress(chipInteraction, pressedScale = 0.94f)
                                .liquidGlass(
                                    backdrop = null,
                                    shape = CircleShape,
                                    tintColor = if (selected) {
                                        accentColor.copy(alpha = if (isLight) 0.20f else 0.30f)
                                    } else {
                                        null
                                    },
                                    borderWidth = if (selected) 1.1.dp else 0.75.dp,
                                )
                                .clickable(interactionSource = chipInteraction, indication = null) {
                                    selectedAmount = amount
                                    copied = false
                                }
                                .padding(horizontal = 14.dp, vertical = 7.dp),
                            contentAlignment = Alignment.Center,
                        ) {
                            Text(
                                text = chipLabel,
                                style = MaterialTheme.typography.labelLarge.copy(
                                    fontWeight = if (selected) FontWeight.SemiBold else FontWeight.Medium,
                                ),
                                color = if (selected) accentColor else MaterialTheme.colorScheme.onBackground,
                            )
                        }
                    }
                }

                Spacer(modifier = Modifier.height(16.dp))

                Box(
                    modifier = Modifier
                        .clip(RoundedCornerShape(22.dp))
                        .background(Color.White, RoundedCornerShape(22.dp))
                        .border(
                            width = 1.dp,
                            color = Color.White.copy(alpha = 0.95f),
                            shape = RoundedCornerShape(22.dp),
                        )
                        .padding(14.dp),
                    contentAlignment = Alignment.Center,
                ) {
                    if (qrBitmap != null) {
                        Image(
                            bitmap = qrBitmap,
                            contentDescription = "UPI QR $SUPPORT_UPI_ID",
                            modifier = Modifier.size(182.dp),
                        )
                    } else {
                        Box(
                            modifier = Modifier.size(182.dp),
                            contentAlignment = Alignment.Center,
                        ) {
                            Text(
                                text = SUPPORT_UPI_ID,
                                color = Color(0xFF0A0F1E),
                                style = MaterialTheme.typography.titleMedium,
                            )
                        }
                    }
                }

                Spacer(modifier = Modifier.height(10.dp))

                Text(
                    text = stringResource(R.string.support_scan_qr_hint),
                    style = MaterialTheme.typography.labelSmall,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                    textAlign = TextAlign.Center,
                )

                Spacer(modifier = Modifier.height(12.dp))

                val copyInteraction = remember { MutableInteractionSource() }
                Row(
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.Center,
                    modifier = Modifier
                        .fillMaxWidth()
                        .liquidGlassPress(copyInteraction, pressedScale = 0.97f)
                        .liquidGlassSurface(
                            shape = CircleShape,
                            tintColor = if (isLight) {
                                Color.Black.copy(alpha = 0.05f)
                            } else {
                                Color.White.copy(alpha = 0.09f)
                            },
                        )
                        .clickable(interactionSource = copyInteraction, indication = null) {
                            clipboardHelper(txt("UPI ID"), SUPPORT_UPI_ID)
                            copied = true
                        }
                        .padding(horizontal = 16.dp, vertical = 10.dp),
                ) {
                    Text(
                        text = SUPPORT_UPI_ID,
                        style = MaterialTheme.typography.bodyMedium.copy(
                            fontFamily = FontFamily.Monospace,
                            fontWeight = FontWeight.SemiBold,
                            fontSize = 14.sp,
                        ),
                        color = MaterialTheme.colorScheme.onBackground,
                        modifier = Modifier.weight(1f),
                    )
                    Spacer(modifier = Modifier.width(8.dp))
                    Text(
                        text = if (copied) {
                            stringResource(R.string.support_copied_upi)
                        } else {
                            stringResource(R.string.support_copy_upi)
                        },
                        style = MaterialTheme.typography.labelMedium.copy(fontWeight = FontWeight.SemiBold),
                        color = if (copied) Color(0xFF30D158) else accentColor,
                    )
                }

                Spacer(modifier = Modifier.height(16.dp))

                Row(
                    modifier = Modifier.fillMaxWidth(),
                    horizontalArrangement = Arrangement.spacedBy(10.dp),
                ) {
                    BlackButton(
                        text = stringResource(R.string.support_maybe_later),
                        modifier = Modifier.weight(1f),
                        onClick = onDismiss,
                    )
                    WhiteButton(
                        text = stringResource(R.string.support_pay_via_upi),
                        modifier = Modifier.weight(1.25f),
                        onClick = {
                            try {
                                val intent = Intent(Intent.ACTION_VIEW, upiUri.toUri()).apply {
                                    addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
                                }
                                context.startActivity(
                                    Intent.createChooser(intent, SUPPORT_PAYEE_NAME).apply {
                                        addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
                                    },
                                )
                            } catch (_: Throwable) {
                                showToast(R.string.support_no_upi_app)
                            }
                        },
                    )
                }
            }
        }
    }
}
