package io.github.hkvk.unabridged.readalong.engine

import android.app.ActivityManager
import android.content.Context
import android.net.ConnectivityManager
import android.os.BatteryManager
import android.os.Build
import android.os.PowerManager

/** Why nothing is transcribed for now. */
enum class Rest { LowBattery, TooHot, ScreenOff, LowMemory }

/** Whether this phone has so little memory, 3 GB or less, that read along may not get the room it needs. */
fun mayLackMemory(context: Context): Boolean {
    val memory = ActivityManager.MemoryInfo().also(context.getSystemService(ActivityManager::class.java)::getMemoryInfo)
    return memory.totalMem < 3L * 1024 * 1024 * 1024
}

/** What the phone can spare. Reading along needs the screen, so with it off there is only work while charging. */
internal class Phone(context: Context) {
    private val power = context.getSystemService(PowerManager::class.java)
    private val battery = context.getSystemService(BatteryManager::class.java)
    private val network = context.getSystemService(ConnectivityManager::class.java)

    private val activities = context.getSystemService(ActivityManager::class.java)

    private val charging: Boolean get() = battery.isCharging

    /** 0, which is not warm at all, where Android can't tell. */
    private val thermalStatus: Int get() = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) power.currentThermalStatus else 0

    fun ahead(streamed: Boolean): Ahead = when {
        streamed && network.isActiveNetworkMetered -> Ahead.OnMeteredData
        thermalStatus >= PowerManager.THERMAL_STATUS_LIGHT -> Ahead.Warm
        charging -> Ahead.Charging
        else -> Ahead.OnBattery
    }

    fun rest(): Rest? = when {
        thermalStatus >= PowerManager.THERMAL_STATUS_MODERATE -> Rest.TooHot
        charging -> null
        power.isPowerSaveMode || battery.getIntProperty(BatteryManager.BATTERY_PROPERTY_CAPACITY) in 1..LOW_PERCENT -> Rest.LowBattery
        !power.isInteractive -> Rest.ScreenOff
        else -> null
    }

    /** Whether Android itself reports low memory right now (even if the model is already loaded). */
    val isLowMemory: Boolean
        get() = memory().lowMemory

    /** About 4 GB or less. Such a phone rarely has [MODEL_BYTES] to spare, so it is given shorter pieces. */
    val isSmall: Boolean = memory().totalMem < SMALL_BYTES

    /** Whether [model] fits beside everything else. Without the room, Android would close apps, this one too. */
    fun hasRoomFor(model: SpeechModel): Boolean {
        val memory = memory()
        val needed = when {
            model.isPack -> PACK_BYTES
            isSmall -> SMALL_MODEL_BYTES
            else -> MODEL_BYTES
        }
        return !memory.lowMemory && memory.availMem - memory.threshold >= needed
    }

    private fun memory() = ActivityManager.MemoryInfo().also(activities::getMemoryInfo)

    private companion object {
        /** The app took 747 MB at most with the English model, about 100 of it its own. */
        const val MODEL_BYTES = 650L * 1024 * 1024

        /**
         * The engine alone, measured on a computer: 155 MB of its own with [SHORT_PIECE_MS] and 145 with Whisper. The
         * rest is the model's file, which Android can drop and read again.
         */
        const val SMALL_MODEL_BYTES = 300L * 1024 * 1024

        /** A language pack took 92 MB at most on a computer, all of it included. */
        const val PACK_BYTES = 150L * 1024 * 1024
        const val SMALL_BYTES = 4L * 1024 * 1024 * 1024
        const val LOW_PERCENT = 15
    }
}
