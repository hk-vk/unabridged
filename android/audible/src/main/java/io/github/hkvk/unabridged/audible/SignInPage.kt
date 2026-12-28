package io.github.hkvk.unabridged.audible

import android.app.Activity
import android.app.PendingIntent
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

private const val CODE = "openid.oa2.authorization_code"

/**
 * Opens Amazon's sign-in page in the person's own browser. Amazon ends on a
 * page of its own that no app can claim, so the tab carries a button, and
 * pressing it has the browser hand that page's address to [SignInReturn].
 */
internal fun openSignInPage(activity: Activity, address: String) {
    val changeable = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) PendingIntent.FLAG_MUTABLE else 0
    val back = PendingIntent.getActivity(
        activity,
        0,
        Intent(activity, SignInReturn::class.java),
        PendingIntent.FLAG_UPDATE_CURRENT or changeable,
    )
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
        val page = intent.data
        if (page?.isHierarchical == true && page.getQueryParameter(CODE) != null) {
            Audible.get(this).finishSignIn(page.toString())
            // Back to the app, which closes the browser tab above it.
            packageManager.getLaunchIntentForPackage(packageName)?.let {
                startActivity(it.addFlags(Intent.FLAG_ACTIVITY_CLEAR_TOP or Intent.FLAG_ACTIVITY_SINGLE_TOP))
            }
        } else {
            Toast.makeText(this, R.string.audible_sign_in_first, Toast.LENGTH_LONG).show()
        }
        finish()
    }
}
