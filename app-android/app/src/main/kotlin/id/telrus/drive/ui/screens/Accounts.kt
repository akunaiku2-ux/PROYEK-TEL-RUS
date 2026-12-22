package id.telrus.drive.ui.screens

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.lazy.items
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.stringResource
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import id.telrus.drive.R
import id.telrus.drive.core.Account
import id.telrus.drive.core.Command
import id.telrus.drive.core.Fn
import id.telrus.drive.core.Query
import id.telrus.drive.ui.ActionButton
import id.telrus.drive.ui.Actions
import id.telrus.drive.ui.Confirm
import id.telrus.drive.ui.EngineButton
import id.telrus.drive.ui.EngineGlyph
import id.telrus.drive.ui.Glyph
import id.telrus.drive.ui.InlineError
import id.telrus.drive.ui.Kind
import id.telrus.drive.ui.Loaded
import id.telrus.drive.ui.Loading
import id.telrus.drive.ui.LocalVm
import id.telrus.drive.ui.Message
import id.telrus.drive.ui.Muted
import id.telrus.drive.ui.Page
import id.telrus.drive.ui.Panel
import id.telrus.drive.ui.Route
import id.telrus.drive.ui.Screen
import id.telrus.drive.ui.Sheet
import id.telrus.drive.ui.StatusLabel
import id.telrus.drive.ui.success
import id.telrus.drive.ui.theme.Space
import id.telrus.drive.ui.theme.numbers

@Composable
fun AccountsScreen(onBack: () -> Unit, onAdd: () -> Unit) {
    val vm = LocalVm.current
    var leaving by remember { mutableStateOf<Account?>(null) }
    Screen(stringResource(R.string.accounts_title), onBack, actions = { EngineGlyph(Fn.START_PHONE, R.drawable.ic_add, R.string.accounts_add, onClick = onAdd) }) {
        Loaded(Query.Accounts) { accounts ->
            Page {
                if (accounts.isEmpty()) {
                    item {
                        Message(R.drawable.ic_person, stringResource(R.string.accounts_empty), stringResource(R.string.accounts_empty_body)) {
                            EngineButton(Fn.START_PHONE, R.string.accounts_add, kind = Kind.Primary, onClick = onAdd)
                        }
                    }
                }
                if (accounts.size > 1) item { Muted(stringResource(R.string.accounts_switch_note)) }
                items(accounts, key = Account::id) { account ->
                    Panel {
                        AccountLine(account)
                        Actions {
                            if (!account.active) {
                                EngineButton(Fn.SWITCH_ACCOUNT, R.string.accounts_switch) { vm.store.execute(Command.SwitchAccount(account.id)) }
                            }
                            EngineButton(Fn.LOGOUT, R.string.accounts_logout, kind = Kind.Quiet, icon = R.drawable.ic_logout) { leaving = account }
                        }
                    }
                }
            }
        }
    }
    leaving?.let { account ->
        Confirm(
            stringResource(R.string.accounts_logout_confirm, account.phoneMasked), stringResource(R.string.accounts_logout_body), R.string.accounts_logout, Fn.LOGOUT,
            onDismiss = { leaving = null },
        ) { vm.store.execute(Command.Logout(account.id)) }
    }
}

@Composable
private fun AccountLine(account: Account) = Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(Space.m)) {
    Glyph(R.drawable.ic_person, tint = MaterialTheme.colorScheme.onSurfaceVariant)
    Text(account.phoneMasked, Modifier.weight(1f), style = MaterialTheme.typography.titleSmall.numbers())
    if (account.active) StatusLabel(R.drawable.ic_check_circle, stringResource(R.string.accounts_active), success)
}

/** Quick switch from the file list. */
@Composable
fun AccountSheet(onDismiss: () -> Unit, go: (String) -> Unit) = Sheet(stringResource(R.string.accounts_title), onDismiss) {
    val vm = LocalVm.current
    val state by vm.state.collectAsStateWithLifecycle()
    val slot = state[Query.Accounts]
    LaunchedEffect(Unit) { vm.store.load(Query.Accounts) }
    val accounts = slot.data
    val error = slot.error
    when {
        accounts != null -> {
            if (accounts.isEmpty()) Muted(stringResource(R.string.accounts_empty_body))
            accounts.forEach { account ->
                AccountLine(account)
                if (!account.active) {
                    EngineButton(Fn.SWITCH_ACCOUNT, R.string.accounts_switch) {
                        onDismiss()
                        vm.store.execute(Command.SwitchAccount(account.id))
                    }
                }
            }
            if (accounts.size > 1) Muted(stringResource(R.string.accounts_switch_note))
        }
        error != null -> InlineError(error)
        else -> Loading()
    }
    Actions {
        EngineButton(Fn.START_PHONE, R.string.accounts_add, icon = R.drawable.ic_add) {
            onDismiss()
            go(Route.SIGN_IN)
        }
        ActionButton(R.string.nav_group_manage, kind = Kind.Quiet) {
            onDismiss()
            go(Route.ACCOUNTS)
        }
    }
}
