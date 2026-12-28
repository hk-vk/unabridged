package io.github.hkvk.unabridged.readalong.engine

import android.content.Context
import android.net.ConnectivityManager
import android.os.BatteryManager
import android.os.Build
import android.os.PowerManager

/** Why nothing is transcribed for now. */
enum class Rest { LowBattery, TooHot, ScreenOff }

/** What the phone can spare. Reading along needs the screen, so with it off there is only work while charging. */
internal class Phone(context: Context) {
    private val power = context.getSystemService(PowerManager::class.java)
    private val battery = context.getSystemService(BatteryManager::class.java)
    private val network = context.getSystemService(ConnectivityManager::class.java)

    private val charging: Boolean get() = battery.isCharging

    fun ahead(streamed: Boolean): Ahead = when {
        streamed && network.isActiveNetworkMetered -> Ahead.OnMeteredData
        charging -> Ahead.Charging
        else -> Ahead.OnBattery
    }

    fun rest(): Rest? = when {
        Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q && power.currentThermalStatus >= PowerManager.THERMAL_STATUS_MODERATE -> Rest.TooHot
        charging -> null
        power.isPowerSaveMode || battery.getIntProperty(BatteryManager.BATTERY_PROPERTY_CAPACITY) in 1..LOW_PERCENT -> Rest.LowBattery
        !power.isInteractive -> Rest.ScreenOff
        else -> null
    }

    private companion object {
        const val LOW_PERCENT = 15
    }
}
