package io.github.hkvk.unabridged.audible

import android.content.ActivityNotFoundException
import android.content.Context
import androidx.browser.customtabs.CustomTabsClient
import androidx.browser.customtabs.CustomTabsIntent
import androidx.core.net.toUri
import io.github.hkvk.unabridged.audible.bridge.bookPage

/** The address of a book's page on Audible's own site. */
fun storePage(store: Store, asin: String): String = bookPage(store.code, asin)

/**
 * Opens a book's page on Audible's own site, where it can be bought. It is a tab of the listener's browser over the app,
 * so going back returns to the book. False when there is no browser.
 */
fun openStorePage(context: Context, store: Store, asin: String): Boolean = try {
    val tab = CustomTabsIntent.Builder().setShowTitle(true).build()
    // Named, so an installed Audible app can't take the page instead. Going back wouldn't return here from there.
    tab.intent.setPackage(CustomTabsClient.getPackageName(context, null))
    tab.launchUrl(context, storePage(store, asin).toUri())
    true
} catch (_: ActivityNotFoundException) {
    false
}
