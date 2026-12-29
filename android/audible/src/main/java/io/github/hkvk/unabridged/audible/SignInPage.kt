package io.github.hkvk.unabridged.audible

import android.app.Activity
import android.app.PendingIntent
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.graphics.Bitmap
import android.net.Uri
import android.os.Build
import android.os.Bundle
import android.widget.RemoteViews
import android.widget.Toast
import androidx.browser.customtabs.CustomTabsClient
import androidx.browser.customtabs.CustomTabsIntent
import androidx.core.graphics.drawable.toBitmap
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withTimeoutOrNull

private const val CODE = "openid.oa2.authorization_code"

/** How long a tap may keep its receiver open. Android allows ten seconds. */
private const val RECEIVER_MS = 8_000L

/** Phones that silently stop an app from opening itself over the browser unless a hidden setting is on. */
private val holdsAppsBack = Build.MANUFACTURER.lowercase() in setOf("xiaomi", "vivo")

/**
 * Opens Amazon's sign-in page in the person's own browser. Amazon ends on a
 * page of its own that no app can claim, so the tab carries a button, and
 * pressing it has the browser hand that page's address to [SignInReturn] or [SignInTap].
 */
internal fun openSignInPage(activity: Activity, address: String) {
    val changeable = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) PendingIntent.FLAG_MUTABLE else 0
    val flags = PendingIntent.FLAG_UPDATE_CURRENT or changeable
    val back = if (holdsAppsBack) {
        val tap = Intent(activity, SignInTap::class.java).addFlags(Intent.FLAG_RECEIVER_FOREGROUND)
        PendingIntent.getBroadcast(activity, 0, tap, flags)
    } else {
        PendingIntent.getActivity(activity, 0, Intent(activity, SignInReturn::class.java), flags)
    }
    val bar = RemoteViews(activity.packageName, R.layout.audible_sign_in_bar)
    val tab = CustomTabsIntent.Builder()
        .setShareState(CustomTabsIntent.SHARE_STATE_OFF)
        .setActionButton(checkMark(activity), activity.getString(R.string.audible_finish_sign_in), back, true)
        .setSecondaryToolbarViews(bar, intArrayOf(R.id.audible_finish), back)
        .build()
    // Named, so an installed Amazon app can't take the page instead.
    tab.intent.setPackage(CustomTabsClient.getPackageName(activity, null))
    tab.launchUrl(activity, Uri.parse(address))
}

private fun checkMark(context: Context): Bitmap = context.getDrawable(R.drawable.audible_check)!!.toBitmap()

/** Takes the address from the browser's button. Shows nothing itself. */
internal class SignInReturn : Activity() {
    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        val address = signedInAddress(intent)
        if (address != null) {
            Audible.get(this).finishSignIn(address)
            openApp()
        } else {
            say(R.string.audible_sign_in_first)
        }
        finish()
    }
}

/** [SignInReturn] where [holdsAppsBack]: it signs in without opening anything, then asks the person to come back. */
internal class SignInTap : BroadcastReceiver() {
    override fun onReceive(context: Context, intent: Intent) {
        val address = signedInAddress(intent) ?: return context.say(R.string.audible_sign_in_first)
        val job = Audible.get(context).finishSignIn(address)
        context.say(R.string.audible_close_page)
        context.openApp()
        val result = goAsync()
        CoroutineScope(Dispatchers.Default).launch {
            withTimeoutOrNull(RECEIVER_MS) { job.join() }
            result.finish()
        }
    }
}

/** The address of the page the browser was on, if Amazon has signed the person in there. */
private fun signedInAddress(intent: Intent): String? =
    intent.data?.takeIf { it.isHierarchical && it.getQueryParameter(CODE) != null }?.toString()

/** Back to the app, which closes the browser tab above it. */
private fun Context.openApp() {
    packageManager.getLaunchIntentForPackage(packageName)?.let {
        val top = Intent.FLAG_ACTIVITY_CLEAR_TOP or Intent.FLAG_ACTIVITY_SINGLE_TOP
        startActivity(it.addFlags(if (this is Activity) top else top or Intent.FLAG_ACTIVITY_NEW_TASK))
    }
}

private fun Context.say(words: Int) = Toast.makeText(applicationContext, words, Toast.LENGTH_LONG).show()
