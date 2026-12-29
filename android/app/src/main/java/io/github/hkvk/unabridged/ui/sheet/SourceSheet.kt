package io.github.hkvk.unabridged.ui.sheet

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import io.github.hkvk.unabridged.R
import io.github.hkvk.unabridged.audible.Account
import io.github.hkvk.unabridged.audiobookshelf.AbsAccount
import io.github.hkvk.unabridged.book.BookSource
import io.github.hkvk.unabridged.theme.Type
import io.github.hkvk.unabridged.ui.kit.Text
import androidx.compose.foundation.Image
import androidx.compose.ui.graphics.ColorFilter

/** Sheet that switches Home and Library between All books, each account, and Your files. */
@Composable
fun SourceSheet(
    state: SheetState,
    selectedSource: BookSource?,
    audibleAccount: Account,
    absAccount: AbsAccount,
    counts: Map<BookSource, Int>,
    colors: SheetColors,
    onSelect: (BookSource?) -> Unit,
    onConnectAbs: () -> Unit,
    onOpenSettings: () -> Unit,
) = SheetHost(state, colors) {
    Column(Modifier.fillMaxWidth().padding(bottom = 12.dp)) {
        Text("Show books from", Type.section, Modifier.padding(horizontal = 20.dp, vertical = 8.dp), colors.ink)
        val total = counts.values.sum()
        SourceRow(
            title = "All books",
            subtitle = if (total == 1) "1 book" else "$total books",
            selected = selectedSource == null,
            badgeText = "A",
            badgeColor = colors.ink,
            badgeInk = colors.surface,
            colors = colors,
            onClick = {
                onSelect(null)
                state.hide()
            },
        )
        if (audibleAccount is Account.SignedIn) {
            val n = counts[BookSource.Audible] ?: 0
            SourceRow(
                title = audibleAccount.name.ifBlank { "Audible" },
                subtitle = "${audibleAccount.store.name}, $n ${if (n == 1) "book" else "books"}",
                selected = selectedSource == BookSource.Audible,
                badgeText = audibleAccount.name.firstOrNull()?.uppercase() ?: "A",
                badgeColor = colors.accent,
                badgeInk = colors.surface,
                colors = colors,
                onClick = {
                    onSelect(BookSource.Audible)
                    state.hide()
                },
            )
        }
        if (absAccount is AbsAccount.Connected) {
            val n = counts[BookSource.Audiobookshelf] ?: 0
            val status = if (absAccount.offline) "Offline" else "Audiobookshelf"
            SourceRow(
                title = absAccount.host,
                subtitle = "$status, $n ${if (n == 1) "book" else "books"}",
                selected = selectedSource == BookSource.Audiobookshelf,
                badgeText = "S",
                badgeColor = colors.ink,
                badgeInk = colors.surface,
                colors = colors,
                onClick = {
                    onSelect(BookSource.Audiobookshelf)
                    state.hide()
                },
            )
        }
        val localCount = counts[BookSource.Local] ?: 0
        SourceRow(
            title = "Your files",
            subtitle = if (localCount == 1) "1 book on this phone" else "$localCount books on this phone",
            selected = selectedSource == BookSource.Local,
            badgeText = null,
            badgeColor = colors.fill,
            badgeInk = colors.ink,
            iconRes = R.drawable.ic_folder,
            colors = colors,
            onClick = {
                onSelect(BookSource.Local)
                state.hide()
            },
        )
        Box(
            Modifier
                .fillMaxWidth()
                .padding(horizontal = 20.dp, vertical = 8.dp)
                .height(1.dp)
                .background(colors.line),
        )
        if (absAccount is AbsAccount.SignedOut) {
            ActionRow(
                title = "Connect Audiobookshelf",
                iconRes = R.drawable.ic_plus,
                colors = colors,
                onClick = {
                    state.hide()
                    onConnectAbs()
                },
            )
        }
        ActionRow(
            title = "Settings",
            iconRes = R.drawable.ic_account,
            colors = colors,
            onClick = {
                state.hide()
                onOpenSettings()
            },
        )
    }
}

@Composable
private fun SourceRow(
    title: String,
    subtitle: String,
    selected: Boolean,
    badgeText: String?,
    badgeColor: Color,
    badgeInk: Color,
    colors: SheetColors,
    iconRes: Int? = null,
    onClick: () -> Unit,
) = Row(
    Modifier
        .fillMaxWidth()
        .semantics { this.selected = selected }
        .clickable(onClick = onClick)
        .padding(horizontal = 20.dp, vertical = 10.dp),
    Arrangement.spacedBy(14.dp),
    Alignment.CenterVertically,
) {
    Box(
        Modifier.size(42.dp).clip(CircleShape).background(badgeColor),
        Alignment.Center,
    ) {
        if (iconRes != null) {
            Image(painterResource(iconRes), null, Modifier.size(20.dp), colorFilter = ColorFilter.tint(badgeInk))
        } else {
            Text(badgeText.orEmpty(), Type.section, color = badgeInk)
        }
    }
    Column(Modifier.weight(1f)) {
        Text(title, Type.body, color = colors.ink)
        Text(subtitle, Type.caption, color = colors.soft)
    }
    if (selected) {
        Image(painterResource(R.drawable.ic_tick), "Selected", Modifier.size(20.dp), colorFilter = ColorFilter.tint(colors.accent))
    }
}

@Composable
private fun ActionRow(
    title: String,
    iconRes: Int,
    colors: SheetColors,
    onClick: () -> Unit,
) = Row(
    Modifier
        .fillMaxWidth()
        .clickable(onClick = onClick)
        .padding(horizontal = 20.dp, vertical = 12.dp),
    Arrangement.spacedBy(14.dp),
    Alignment.CenterVertically,
) {
    Box(Modifier.size(42.dp), Alignment.Center) {
        Image(painterResource(iconRes), null, Modifier.size(21.dp), colorFilter = ColorFilter.tint(colors.ink))
    }
    Text(title, Type.body, color = colors.ink)
}
