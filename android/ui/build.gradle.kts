import org.jetbrains.kotlin.gradle.dsl.JvmTarget

plugins {
    id("com.android.library")
    id("org.jetbrains.kotlin.android")
    id("org.jetbrains.kotlin.plugin.compose")
}

// The phone's UI library: tokens, theme, components and bot faces (docs/mobile-design.md). It never uses the core's
// bindings, so screens adapt core types to its plain data. The Kotlin package stays work.mousse.mobile.
android {
    namespace = "work.mousse.mobile.ui"
    compileSdk = 36

    defaultConfig {
        minSdk = 24
    }

    // The library's code reads the fonts and bot faces from assets, so it owns them; apps get them merged in.
    sourceSets.getByName("main").assets.srcDir("../../assets")

    buildFeatures {
        compose = true
    }
    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }
}

kotlin {
    compilerOptions { jvmTarget.set(JvmTarget.JVM_17) }
}

dependencies {
    api("androidx.compose.material3:material3:1.3.2")
    implementation("androidx.activity:activity-compose:1.10.1")
    implementation("org.jetbrains.kotlinx:kotlinx-coroutines-android:1.10.2")
}
