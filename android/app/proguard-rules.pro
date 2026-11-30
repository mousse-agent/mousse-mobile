# UniFFI/JNA look up library methods, callbacks and structure fields at runtime.
-keep class uniffi.** { *; }
-keep class com.sun.jna.** { *; }

# The Rust platform verifier looks up these JVM classes through JNI.
-keep class org.rustls.platformverifier.** { *; }
-keep class work.mousse.mobile.Verifier { *; }

# JNA also ships desktop window helpers. Android never calls those helpers.
-dontwarn java.awt.Component
-dontwarn java.awt.GraphicsEnvironment
-dontwarn java.awt.HeadlessException
-dontwarn java.awt.Window
