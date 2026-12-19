package com.lagradost.cloudstream3.ui.account

import android.content.Intent
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.core.animateDpAsState
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.focusGroup
import androidx.compose.foundation.indication
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Scaffold
import androidx.compose.material3.Text
import androidx.compose.material3.ripple
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.LaunchedEffect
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
import androidx.compose.ui.graphics.luminance
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.FocusRequester.Companion.FocusRequesterFactory.component2
import androidx.compose.ui.focus.focusProperties
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.focus.onFocusChanged
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.tooling.preview.PreviewLightDark
import androidx.compose.ui.unit.dp
import androidx.compose.ui.window.DialogProperties
import coil3.compose.AsyncImage
import com.lagradost.cloudstream3.CloudStreamApp
import com.lagradost.cloudstream3.CommonActivity.showToast
import com.lagradost.cloudstream3.R
import com.lagradost.cloudstream3.mvvm.logError
import com.lagradost.cloudstream3.ui.account.ProfileThemeHelper.resolveProfileTheme
import com.lagradost.cloudstream3.ui.settings.SettingsFragmentScreen.launchSafe
import com.lagradost.cloudstream3.utils.DataStoreHelper
import com.lagradost.cloudstream3.utils.DataStoreHelper.Account
import com.lagradost.cloudstream3.utils.txt
import com.lagradost.cloudstream4.compose.ActionDialog
import com.lagradost.cloudstream4.compose.BlackButton
import com.lagradost.cloudstream4.compose.BlackTextField
import com.lagradost.cloudstream4.compose.EMULATOR
import com.lagradost.cloudstream4.compose.LocalHazeState
import com.lagradost.cloudstream4.compose.PHONE
import com.lagradost.cloudstream4.compose.RoundedShape
import com.lagradost.cloudstream4.compose.TV
import com.lagradost.cloudstream4.compose.WhiteButton
import com.lagradost.cloudstream4.compose.WhiteIconButton
import com.lagradost.cloudstream4.compose.circle
import com.lagradost.cloudstream4.compose.circleBorder
import com.lagradost.cloudstream4.compose.focusOutline
import com.lagradost.cloudstream4.compose.isLayout
import com.lagradost.cloudstream4.compose.liquidAtmosphericCanvas
import com.lagradost.cloudstream4.compose.liquidDialogContainerColor
import com.lagradost.cloudstream4.compose.liquidGlass
import com.lagradost.cloudstream4.compose.liquidGlassPress
import com.lagradost.cloudstream4.compose.liquidGlassRimBrush
import com.lagradost.cloudstream4.compose.liquidGlassSurface
import com.lagradost.cloudstream4.compose.rounded
import com.lagradost.cloudstream4.compose.whiteOutline
import com.lagradost.cloudstream4.state.SearchableData
import com.lagradost.cloudstream4.state.sortByInt
import com.lagradost.cloudstream4.theme.CloudStreamPreviewTheme
import com.mihon.material.padding
import com.mihon.presentation.settings.widget.SwitchPreferenceWidget
import com.mihon.presentation.settings.widget.TextPreferenceWidget
import dev.chrisbanes.haze.hazeSource
import dev.chrisbanes.haze.rememberHazeState
import kotlinx.collections.immutable.toPersistentMap

@PreviewLightDark
@Composable
fun Preview() {
    CloudStreamPreviewTheme {
        AccountScreen.Content(
            state = AccountState(
                canEditAccount = false,
                editAccount = Account(
                    keyIndex = 1,
                    name = "Hello world",
                    defaultImageIndex = 2,
                    lockPin = "1234"
                ),
                accounts = SearchableData.from(
                    data =
                        (0..7).associateWith { index ->
                            Account(
                                keyIndex = index,
                                name = "hello $index",
                                defaultImageIndex = index,
                                lockPin = if (index % 2 == 1) {
                                    "1234"
                                } else {
                                    null
                                }
                            )
                        }.toPersistentMap(),
                    sortedBy = sortByInt { it.keyIndex },
                ),
            ), onAction = {})
    }
}

object AccountScreen {
    @Composable
    fun Content(
        state: AccountState,
        onAction: (AccountAction) -> Unit,
        onApplyAppTheme: (ProfileThemePreset) -> Unit = {},
    ) {
        if (state.editAccount != null) {
            EditAccountDialog(
                exists = state.accounts.data.containsKey(state.editAccount.keyIndex),
                account = state.editAccount,
                onAction = onAction,
                onApplyAppTheme = onApplyAppTheme,
            )
        }

        val hazeState = rememberHazeState()
        val pageBg = MaterialTheme.colorScheme.background
        val activeAccount = state.accounts.data[state.lastLoginKeyIndex] ?: state.accounts.data.values.firstOrNull()
        val activeTheme = remember(activeAccount) {
            activeAccount?.resolveProfileTheme() ?: ProfileThemeHelper.presets.first()
        }

        CompositionLocalProvider(LocalHazeState provides hazeState) {
            Scaffold(containerColor = pageBg) { contentPadding ->
                Box(
                    modifier = Modifier
                        .fillMaxSize()
                        .liquidAtmosphericCanvas(
                            accentColor = activeTheme.primaryColor,
                            secondaryColor = activeTheme.secondaryColor,
                        )
                        .hazeSource(hazeState)
                        .padding(contentPadding)
                ) {
                    val (edit, accounts) = remember { FocusRequester.createRefs() }

                    Column(
                        modifier = Modifier
                            .fillMaxSize()
                            .verticalScroll(rememberScrollState())
                            .statusBarsPadding()
                            .navigationBarsPadding()
                            .padding(horizontal = 16.dp),
                        horizontalAlignment = Alignment.CenterHorizontally,
                        verticalArrangement = Arrangement.Center
                    ) {
                        Spacer(modifier = Modifier.height(52.dp))
                        Text(
                            text = if (state.canEditAccount) stringResource(R.string.manage_accounts) else stringResource(
                                R.string.select_an_account
                            ),
                            style = MaterialTheme.typography.headlineMedium.copy(fontWeight = FontWeight.Bold),
                            textAlign = TextAlign.Center,
                        )
                        Spacer(modifier = Modifier.height(8.dp))
                        Box(
                            modifier = Modifier
                                .liquidGlassSurface(
                                    shape = CircleShape,
                                    tintColor = activeTheme.primaryColor.copy(alpha = 0.16f),
                                )
                                .padding(horizontal = 14.dp, vertical = 6.dp),
                        ) {
                            Text(
                                text = "${stringResource(R.string.profile_theme_title)} • ${activeTheme.name}",
                                style = MaterialTheme.typography.labelMedium,
                                color = activeTheme.secondaryColor,
                            )
                        }
                        Spacer(modifier = Modifier.height(22.dp))

                        AccountsRow(
                            state = state, onAction = onAction,
                            modifier = Modifier
                                .focusRequester(accounts)
                                .focusProperties {
                                    up = edit
                                })

                        Spacer(modifier = Modifier.height(80.dp))
                    }

                    WhiteIconButton(
                        glass = true,
                        onClick = {
                            onAction(AccountAction.SetEditMode(!state.canEditAccount))
                        },
                        modifier = Modifier
                            .align(Alignment.TopEnd)
                            .statusBarsPadding()
                            .padding(16.dp)
                            .focusRequester(edit)
                            .focusProperties {
                                down = accounts
                            }
                    ) {
                        Icon(
                            painter = if (state.canEditAccount) {
                                painterResource(R.drawable.close_24px)
                            } else {
                                painterResource(R.drawable.edit_24px)
                            },
                            contentDescription = stringResource(R.string.manage_accounts)
                        )
                    }
                }
            }
        }
    }

    enum class WaitForDialogType {
        RemoveLock,
        NewPassword,
        DeleteAccount,
        NewProfileUrl,
        NewProfilePicture,
        Login,
    }

    @Composable
    fun WaitForDialog(
        type: WaitForDialogType,
        onDismissRequest: () -> Unit,
        account: Account,
        onAction: (AccountAction) -> Unit
    ) {
        when (type) {
            WaitForDialogType.RemoveLock -> {
                if (account.lockPin != null) {
                    EnterPinDialog(
                        expected = account.lockPin,
                        onDismissRequest = onDismissRequest,
                        onCorrect = {
                            onAction(AccountAction.EditAccount(account.copy(lockPin = null)))
                        }
                    )
                }
            }

            WaitForDialogType.Login -> {
                if (account.lockPin != null) {
                    EnterPinDialog(
                        expected = account.lockPin,
                        onDismissRequest = onDismissRequest,
                        onCorrect = {
                            onAction(AccountAction.SaveAccount(account))
                            onAction(AccountAction.EditAccount(null))
                        }
                    )
                }
            }

            WaitForDialogType.NewPassword -> {
                SetPinDialog(
                    onDismissRequest = onDismissRequest,
                    onSet = { newLockPin ->
                        onAction(AccountAction.EditAccount(account.copy(lockPin = newLockPin)))
                    })
            }

            WaitForDialogType.DeleteAccount -> {
                ActionDialog(
                    title = stringResource(R.string.delete),
                    text = stringResource(R.string.delete_message, account.name),
                    confirm = {
                        onAction(AccountAction.DeleteAccount(account.keyIndex))
                        onAction(AccountAction.EditAccount(null))
                        onDismissRequest()
                    },
                    dismiss = onDismissRequest,
                    confirmText = stringResource(R.string.delete),
                    dismissText = stringResource(R.string.cancel)
                )
            }

            WaitForDialogType.NewProfilePicture -> {
                SetPictureDialog(
                    account = account,
                    onDismissRequest = onDismissRequest,
                    onSet = { newImage ->
                        onAction(
                            AccountAction.EditAccount(
                                account.copy(
                                    defaultImageIndex = newImage,
                                    customImage = null
                                )
                            )
                        )
                        onDismissRequest()
                    })
            }

            WaitForDialogType.NewProfileUrl -> {
                SetUrlDialog(onDismissRequest = onDismissRequest, onSet = { newImage ->
                    onAction(AccountAction.EditAccount(account.copy(customImage = newImage)))
                    onDismissRequest()
                })
            }
        }
    }

    @Composable
    fun EditAccountDialog(
        exists: Boolean,
        account: Account,
        onAction: (AccountAction) -> Unit,
        onApplyAppTheme: (ProfileThemePreset) -> Unit = {},
    ) {
        val selectFileSelector =
            rememberLauncherForActivityResult(ActivityResultContracts.OpenDocument()) { uri ->
                // It lies, it can be null if file manager quits.
                if (uri == null) return@rememberLauncherForActivityResult
                val context = CloudStreamApp.context ?: return@rememberLauncherForActivityResult

                try {
                    context.contentResolver.takePersistableUriPermission(
                        uri,
                        Intent.FLAG_GRANT_READ_URI_PERMISSION
                    )
                    onAction(AccountAction.EditAccount(account = account.copy(customImage = uri.toString())))
                } catch (t: Throwable) {
                    logError(t)
                }
            }

        var pendingDialog by remember { mutableStateOf<WaitForDialogType?>(null) }
        pendingDialog?.let { waitType ->
            WaitForDialog(
                type = waitType,
                onDismissRequest = { pendingDialog = null },
                account = account,
                onAction = onAction
            )
        }

        val focusRequester = remember { FocusRequester() }
        LaunchedEffect(Unit) {
            focusRequester.requestFocus()
        }

        val isTv = isLayout(TV)
        val context = LocalContext.current
        val selectedTheme = remember(account) { account.resolveProfileTheme() }
        val isLight = MaterialTheme.colorScheme.background.luminance() > 0.5f
        val dialogShape = RoundedCornerShape(28.dp)

        AlertDialog(
            shape = dialogShape,
            containerColor = liquidDialogContainerColor(),
            modifier = Modifier.border(
                0.75.dp,
                liquidGlassRimBrush(isLight = isLight),
                dialogShape,
            ),
            confirmButton = {
                if (exists) {
                    WhiteButton(text = stringResource(R.string.delete)) {
                        pendingDialog = WaitForDialogType.DeleteAccount
                    }
                }
                WhiteButton(text = stringResource(R.string.sort_apply)) {
                    if (account.lockPin == null) {
                        onAction(AccountAction.SaveAccount(account))
                        onAction(AccountAction.EditAccount(null))
                    } else {
                        pendingDialog = WaitForDialogType.Login
                    }
                }
            },
            dismissButton = {
                BlackButton(
                    text = stringResource(R.string.cancel),
                    modifier = Modifier.focusRequester(focusRequester)
                ) {
                    onAction(AccountAction.EditAccount(null))
                }
            },
            onDismissRequest = {
                /**
                 * For UX reasons we can only dismiss it with the cancel button,
                 * but does not have those issues
                 * */
                if (isTv) {
                    onAction(AccountAction.EditAccount(null))
                }
            },
            text = {
                Column(
                    horizontalAlignment = Alignment.CenterHorizontally,
                    modifier = Modifier.verticalScroll(rememberScrollState())
                ) {
                    AccountImage(
                        selected = false,
                        edit = false,
                        account = account,
                        onClick = {
                            onAction(
                                AccountAction.EditAccount(
                                    account.copy(
                                        customImage = null,
                                        defaultImageIndex = (account.defaultImageIndex + 1) % DataStoreHelper.profileImages.size
                                    )
                                )
                            )
                        },
                        onLongClick = {})
                    Spacer(modifier = Modifier.height(MaterialTheme.padding.medium))

                    BlackTextField(
                        modifier = Modifier.fillMaxWidth(),
                        value = account.name,
                        onValueChange = { newText ->
                            val newName = if (newText.length <= 100) {
                                newText
                            } else {
                                newText.substring(0, 100)
                            }
                            onAction(
                                AccountAction.EditAccount(
                                    account.copy(
                                        name = newName
                                    )
                                )
                            )
                        },
                        keyboardOptions = KeyboardOptions.Default.copy(
                            imeAction = ImeAction.Done,
                            keyboardType = KeyboardType.PersonName,
                        ),
                        placeHolder = stringResource(R.string.name)
                    )

                    Spacer(modifier = Modifier.height(14.dp))

                    Column(
                        modifier = Modifier
                            .fillMaxWidth()
                            .liquidGlassSurface(
                                shape = RoundedCornerShape(20.dp),
                                tintColor = selectedTheme.primaryColor.copy(alpha = if (isLight) 0.09f else 0.12f),
                            )
                            .padding(14.dp),
                        horizontalAlignment = Alignment.Start,
                    ) {
                        Row(
                            modifier = Modifier.fillMaxWidth(),
                            horizontalArrangement = Arrangement.SpaceBetween,
                            verticalAlignment = Alignment.CenterVertically,
                        ) {
                            Text(
                                text = stringResource(R.string.profile_theme_title),
                                style = MaterialTheme.typography.titleSmall.copy(fontWeight = FontWeight.SemiBold),
                            )
                            Text(
                                text = selectedTheme.name,
                                style = MaterialTheme.typography.labelMedium,
                                color = selectedTheme.secondaryColor,
                            )
                        }
                        Spacer(modifier = Modifier.height(10.dp))
                        FlowRow(
                            horizontalArrangement = Arrangement.spacedBy(10.dp),
                            verticalArrangement = Arrangement.spacedBy(10.dp),
                        ) {
                            ProfileThemeHelper.presets.forEach { preset ->
                                val isThemeSelected = selectedTheme.index == preset.index
                                Box(
                                    modifier = Modifier
                                        .size(34.dp)
                                        .clip(CircleShape)
                                        .background(
                                            Brush.linearGradient(
                                                listOf(preset.primaryColor, preset.secondaryColor)
                                            ),
                                            CircleShape,
                                        )
                                        .border(
                                            width = if (isThemeSelected) 2.5.dp else 1.dp,
                                            color = if (isThemeSelected) Color.White else Color.White.copy(alpha = 0.35f),
                                            shape = CircleShape,
                                        )
                                        .clickable {
                                            val updated = if (account.customImage == null) {
                                                account.copy(
                                                    defaultImageIndex = preset.index % DataStoreHelper.profileImages.size,
                                                    profileThemeIndex = preset.index,
                                                )
                                            } else {
                                                account.copy(profileThemeIndex = preset.index)
                                            }
                                            onAction(AccountAction.EditAccount(updated))
                                        },
                                )
                            }
                        }
                        Spacer(modifier = Modifier.height(10.dp))
                        BlackButton(
                            text = stringResource(R.string.profile_theme_sync_app),
                            modifier = Modifier.fillMaxWidth(),
                            onClick = {
                                onAction(AccountAction.SaveAccount(account))
                                showToast(txt(R.string.profile_theme_applied, selectedTheme.name))
                                onApplyAppTheme(selectedTheme)
                            },
                        )
                    }

                    Spacer(modifier = Modifier.height(10.dp))

                    var selectProfileImage by remember { mutableStateOf(false) }


                    TextPreferenceWidget(
                        modifier = Modifier
                            .rounded()
                            .focusOutline(),
                        title = stringResource(R.string.edit_profile_image_title),
                        widget = {
                            Icon(
                                painter = painterResource(R.drawable.add_photo_alternate_24px),
                                contentDescription = null
                            )
                            DropdownMenu(expanded = selectProfileImage, onDismissRequest = {
                                selectProfileImage = false
                            }, shape = RoundedShape()) {
                                DropdownMenuItem(
                                    text = { Text(text = stringResource(R.string.edit_profile_image_url)) },
                                    onClick = {
                                        pendingDialog = WaitForDialogType.NewProfileUrl
                                        selectProfileImage = false
                                    }
                                )
                                DropdownMenuItem(
                                    text = { Text(text = stringResource(R.string.edit_profile_image_picker)) },
                                    onClick = {
                                        selectFileSelector.launchSafe(arrayOf("image/*"))
                                        selectProfileImage = false
                                    }
                                )
                                DropdownMenuItem(
                                    text = { Text(text = stringResource(R.string.edit_profile_image_default)) },
                                    onClick = {
                                        pendingDialog = WaitForDialogType.NewProfilePicture
                                        selectProfileImage = false
                                    }
                                )
                            }
                        },
                        onPreferenceClick = {
                            selectProfileImage = true
                        }
                    )

                    if (account.keyIndex != 0) {
                        SwitchPreferenceWidget(
                            modifier = Modifier
                                .rounded()
                                .focusOutline(),
                            title = stringResource(R.string.lock_profile),
                            checked = account.lockPin != null,
                            onCheckedChanged = {
                                pendingDialog = if (account.lockPin == null) {
                                    WaitForDialogType.NewPassword
                                } else {
                                    WaitForDialogType.RemoveLock
                                }
                            })
                    }

                }
            }
        )
    }


    @Composable
    fun AccountsRow(
        state: AccountState,
        onAction: (AccountAction) -> Unit,
        modifier: Modifier = Modifier,
    ) {
        FlowRow(
            modifier = modifier.focusGroup(),
            horizontalArrangement = Arrangement.spacedBy(
                MaterialTheme.padding.medium,
                alignment = Alignment.Start
            ),
            verticalArrangement = Arrangement.spacedBy(
                MaterialTheme.padding.medium,
                alignment = Alignment.CenterVertically
            ),
        ) {
            state.accounts.sorted.forEach { key ->
                val account = state.accounts.data[key]!!
                Account(
                    edit = state.canEditAccount,
                    account = account,
                    onAction = onAction,
                    selected = state.lastLoginKeyIndex == account.keyIndex
                )
            }

            var hasFocus by remember { mutableStateOf(false) }
            val interactionSource = remember { MutableInteractionSource() }
            Column(
                horizontalAlignment = Alignment.CenterHorizontally,
                modifier = Modifier
                    .width(124.dp)
                    .liquidGlassPress(interactionSource, pressedScale = 0.96f)
                    .liquidGlassSurface(shape = RoundedCornerShape(24.dp))
                    .onFocusChanged { newFocus ->
                        hasFocus = newFocus.hasFocus
                    }
                    .clickable(interactionSource = interactionSource, indication = null) {
                        onAction(AccountAction.NewAccount)
                    }
                    .padding(horizontal = 10.dp, vertical = 14.dp)
            ) {
                Box(
                    modifier = Modifier
                        .size(84.dp)
                        .border(
                            1.5.dp,
                            MaterialTheme.colorScheme.onBackground.copy(alpha = 0.22f),
                            CircleShape
                        )
                        .circle()
                        .background(Color.White.copy(alpha = 0.08f))
                        .whiteOutline(hasFocus = hasFocus, shape = CircleShape)
                        .indication(
                            interactionSource = interactionSource,
                            indication = ripple()
                        ),
                    contentAlignment = Alignment.Center,
                ) {
                    Icon(
                        painter = painterResource(R.drawable.add_24px),
                        contentDescription = stringResource(R.string.add_account),
                        tint = MaterialTheme.colorScheme.onBackground,
                        modifier = Modifier.size(32.dp)
                    )
                }
                Spacer(Modifier.height(10.dp))
                Text(
                    text = stringResource(R.string.add_account),
                    style = MaterialTheme.typography.bodyMedium.copy(fontWeight = FontWeight.Medium),
                    textAlign = TextAlign.Center,
                )
            }
        }
    }

    @Composable
    fun PinTextField(value: String, onValueChange: (String) -> Unit) {
        BlackTextField(
            value = value, keyboardOptions = KeyboardOptions.Default.copy(
                imeAction = ImeAction.Done,
                autoCorrectEnabled = false,
                keyboardType = KeyboardType.NumberPassword,
            ), placeHolder = stringResource(R.string.pin), onValueChange = onValueChange
        )
    }

    @Composable
    fun EnterPinDialog(expected: String, onDismissRequest: (() -> Unit), onCorrect: (() -> Unit)) {
        AlertDialog(
            shape = RoundedCornerShape(28.dp),
            containerColor = liquidDialogContainerColor(),
            onDismissRequest = onDismissRequest,
            confirmButton = {},
            dismissButton = {
                BlackButton(text = stringResource(R.string.cancel), onClick = onDismissRequest)
            },
            text = {
                var inputText by remember { mutableStateOf("") }
                var hasError by remember { mutableStateOf(false) }
                Column {
                    PinTextField(
                        value = inputText,
                        onValueChange = { newText ->
                            if (newText.length == expected.length) {
                                if (newText == expected) {
                                    onCorrect()
                                    onDismissRequest()
                                } else {
                                    inputText = ""
                                    hasError = true
                                }
                            } else {
                                inputText = newText
                            }
                        },
                    )
                    Spacer(modifier = Modifier.height(MaterialTheme.padding.medium))
                    if (hasError) {
                        Text(text = stringResource(R.string.pin_error_incorrect))
                    }
                }
            },
            title = {
                Text(text = stringResource(R.string.enter_pin))
            })
    }

    @Composable
    fun SetPinDialog(onDismissRequest: (() -> Unit), onSet: ((String) -> Unit)) {
        var inputText by remember { mutableStateOf("") }
        AlertDialog(
            shape = RoundedCornerShape(28.dp),
            containerColor = liquidDialogContainerColor(),
            onDismissRequest = onDismissRequest,
            confirmButton = {
                if (inputText.length == 4) {
                    WhiteButton(
                        text = stringResource(R.string.sort_apply),
                        onClick = {
                            onSet(inputText)
                            onDismissRequest()
                        })
                }
            },
            dismissButton = {
                BlackButton(text = stringResource(R.string.cancel), onClick = onDismissRequest)
            },
            text = {
                PinTextField(
                    value = inputText,
                    onValueChange = { newText ->
                        /**
                         * We require isDigit for SetPin,
                         * but do not for the EnterPin to avoid inaccessable accounts
                         * */
                        val newTextFilter = if (newText.all(Char::isDigit)) {
                            newText
                        } else {
                            newText.filter(Char::isDigit)
                        }

                        inputText = if (newTextFilter.length <= 4) {
                            newTextFilter
                        } else {
                            newTextFilter.substring(0, 4)
                        }
                    },
                )
            },
            title = {
                Text(text = stringResource(R.string.enter_pin))
            })
    }

    @Composable
    fun SetUrlDialog(onDismissRequest: (() -> Unit), onSet: ((String) -> Unit)) {
        var inputText by remember { mutableStateOf("") }
        AlertDialog(
            shape = RoundedCornerShape(28.dp),
            containerColor = liquidDialogContainerColor(),
            onDismissRequest = onDismissRequest,
            confirmButton = {
                WhiteButton(
                    text = stringResource(R.string.sort_apply),
                    onClick = {
                        onSet(inputText)
                        onDismissRequest()
                    })
            },
            dismissButton = {
                BlackButton(text = stringResource(R.string.cancel), onClick = onDismissRequest)
            },
            text = {
                BlackTextField(
                    value = inputText,
                    onValueChange = { newText ->
                        inputText = newText
                    },
                    placeHolder = stringResource(R.string.edit_profile_image_hint)
                )
            },
            title = {
                Text(text = stringResource(R.string.edit_profile_image_title))
            })
    }

    @Composable
    fun SetPictureDialog(
        account: Account,
        onDismissRequest: (() -> Unit),
        onSet: ((Int) -> Unit)
    ) {
        AlertDialog(
            properties = DialogProperties(usePlatformDefaultWidth = false),
            shape = RoundedCornerShape(28.dp),
            containerColor = liquidDialogContainerColor(),
            onDismissRequest = onDismissRequest,
            confirmButton = { },
            dismissButton = {
                BlackButton(text = stringResource(R.string.cancel), onClick = onDismissRequest)
            },
            text = {
                FlowRow(
                    modifier = Modifier.focusGroup(),
                    horizontalArrangement = Arrangement.spacedBy(
                        MaterialTheme.padding.medium,
                        alignment = Alignment.Start
                    ),
                    verticalArrangement = Arrangement.spacedBy(
                        MaterialTheme.padding.medium,
                        alignment = Alignment.CenterVertically
                    ),
                ) {
                    for (i in DataStoreHelper.profileImages.indices) {
                        AccountImage(
                            edit = false,
                            showName = false,
                            selected = account.defaultImageIndex == i,
                            account = account.copy(
                                customImage = null,
                                defaultImageIndex = i,
                                lockPin = null
                            ),
                            onClick = {
                                onSet(i)
                            },
                            onLongClick = {})
                    }
                }
            },
            title = {
                Text(text = stringResource(R.string.edit_profile_image_title))
            })
    }

    @Composable
    fun AccountImage(
        /** If we should show the edit pen */
        edit: Boolean,
        /** If this element should have focus */
        selected: Boolean,
        /** If we should show the name under the picture */
        showName: Boolean = true,
        account: Account,
        onClick: () -> Unit,
        onLongClick: () -> Unit
    ) {
        val image = account.customImage
            ?: DataStoreHelper.profileImages[account.defaultImageIndex % DataStoreHelper.profileImages.size]
        val theme = remember(account) { account.resolveProfileTheme() }

        val interactionSource = remember { MutableInteractionSource() }
        var hasFocus by remember { mutableStateOf(false) }
        val cardWidth = if (showName) 124.dp else 96.dp
        val avatarSize = if (showName) 84.dp else 80.dp
        val focusRequester = remember { FocusRequester() }
        LaunchedEffect(Unit) {
            if (selected) {
                focusRequester.requestFocus()
            }
        }
        val cardShape = RoundedCornerShape(24.dp)
        val haloBrush = Brush.linearGradient(listOf(theme.primaryColor, theme.secondaryColor))
        Column(
            horizontalAlignment = Alignment.CenterHorizontally,
            modifier = Modifier
                .width(cardWidth)
                .focusRequester(focusRequester)
                .onFocusChanged { newFocus ->
                    hasFocus = newFocus.hasFocus
                }
                .liquidGlassPress(interactionSource, pressedScale = 0.96f)
                .let { base ->
                    if (showName) {
                        base.liquidGlassSurface(
                            shape = cardShape,
                            tintColor = if (selected) theme.primaryColor.copy(alpha = 0.16f) else null,
                            borderWidth = if (selected) 1.25.dp else 0.75.dp,
                        )
                    } else {
                        base
                    }
                }
                .combinedClickable(
                    interactionSource = interactionSource,
                    indication = null,
                    onClick = onClick,
                    onLongClick = onLongClick
                )
                .padding(horizontal = if (showName) 10.dp else 4.dp, vertical = if (showName) 14.dp else 4.dp)
        ) {
            Box(
                modifier = Modifier
                    .size(avatarSize)
                    .border(
                        width = if (selected) 2.5.dp else 1.5.dp,
                        brush = haloBrush,
                        shape = CircleShape,
                    )
                    .padding(3.dp),
                contentAlignment = Alignment.Center
            ) {
                AsyncImage(
                    model = image,
                    modifier = Modifier
                        .circleBorder(avatarSize - 6.dp)
                        .whiteOutline(hasFocus = hasFocus, shape = CircleShape)
                        .indication(interactionSource = interactionSource, indication = ripple()),
                    contentDescription = account.name,
                    contentScale = ContentScale.Crop,
                    alpha = if (edit) {
                        0.6f
                    } else {
                        1.0f
                    }
                )

                if (account.lockPin != null) {
                    Box(
                        contentAlignment = Alignment.TopEnd, modifier = Modifier
                            .fillMaxSize()
                    ) {
                        Icon(
                            painter = painterResource(R.drawable.video_locked),
                            contentDescription = null,
                            tint = MaterialTheme.colorScheme.onBackground,
                            modifier = Modifier
                                .size(24.dp)
                                .liquidGlassSurface(shape = CircleShape)
                                .padding(4.dp)
                        )
                    }
                }

                this@Column.AnimatedVisibility(
                    visible = edit,
                    enter = fadeIn(),
                    exit = fadeOut()
                ) {
                    Icon(
                        painter = painterResource(R.drawable.edit_24px),
                        contentDescription = null,
                        tint = Color.White,
                        modifier = Modifier.size(32.dp),
                    )
                }
            }
            if (showName) {
                Spacer(Modifier.height(10.dp))
                Text(
                    text = account.name,
                    style = MaterialTheme.typography.bodyMedium.copy(fontWeight = FontWeight.SemiBold),
                    textAlign = TextAlign.Center,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis
                )
                Spacer(Modifier.height(2.dp))
                Text(
                    text = theme.name,
                    style = MaterialTheme.typography.labelSmall,
                    color = theme.secondaryColor,
                    textAlign = TextAlign.Center,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis
                )
            }
        }
    }

    @Composable
    fun Account(
        edit: Boolean,
        selected: Boolean,
        account: Account,
        onAction: (AccountAction) -> Unit
    ) {
        var waitForLock by remember { mutableStateOf(false) }
        if (waitForLock && account.lockPin != null) {
            EnterPinDialog(
                expected = account.lockPin,
                onDismissRequest = {
                    waitForLock = false
                }, onCorrect = {
                    onAction(AccountAction.LoginWithAccount(account.keyIndex))
                })
        }

        AccountImage(selected = selected, edit = edit, account = account, onClick = {
            if (edit) {
                onAction(AccountAction.EditAccount(account))
            } else if (account.lockPin != null) {
                waitForLock = true
            } else {
                onAction(AccountAction.LoginWithAccount(account.keyIndex))
            }
        }, onLongClick = {
            /** Long click -> edit without having to press the edit button for better UX */
            onAction(AccountAction.EditAccount(account))
        })
    }
}