# The Rust library finds these by name.
-keep class com.sun.jna.** { *; }
-keepclassmembers class * extends com.sun.jna.** { public *; }
-keep class io.github.hkvk.unabridged.audible.bridge.** { *; }
-dontwarn java.awt.**
