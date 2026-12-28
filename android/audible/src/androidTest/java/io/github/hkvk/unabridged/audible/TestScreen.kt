package io.github.hkvk.unabridged.audible

import android.app.Activity
import android.os.Build
import android.os.Bundle
import android.view.WindowManager

/** An empty screen. Without one in front, Android freezes the tests and won't start a download. */
class TestScreen : Activity() {
    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        window.addFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON)
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O_MR1) {
            setShowWhenLocked(true)
            setTurnScreenOn(true)
        }
    }
}
