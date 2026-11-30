import java.util.Properties
import org.jetbrains.kotlin.gradle.dsl.JvmTarget

plugins {
    id("com.android.application") version "8.13.2"
    id("org.jetbrains.kotlin.android") version "2.2.21"
    id("org.jetbrains.kotlin.plugin.compose") version "2.2.21"
}

val releaseVersion = Properties().apply {
    file("../../version.properties").inputStream().use { load(it) }
}

val signingFile = providers.environmentVariable("MOUSSE_ANDROID_SIGNING_PROPERTIES")
    .map { file(it) }
val uploadProperties = Properties().apply {
    signingFile.orNull?.inputStream()?.use { load(it) }
}

android {
    namespace = "work.mousse.mobile"
    compileSdk = 36
    ndkVersion = "28.2.13676358"
    System.getenv("ANDROID_NDK_HOME")?.let { ndkPath = it }

    defaultConfig {
        applicationId = "work.mousse.mobile"
        minSdk = 24
        targetSdk = 36
        versionCode = releaseVersion.getProperty("build").toInt()
        versionName = releaseVersion.getProperty("version")
        ndk {
            abiFilters += "arm64-v8a"
            if (!signingFile.isPresent) abiFilters += "x86_64"
        }
    }

    if (signingFile.isPresent) {
        signingConfigs.create("upload") {
            val config = signingFile.get()
            storeFile = config.parentFile.resolve(uploadProperties.getProperty("storeFile"))
            storePassword = uploadProperties.getProperty("storePassword")
            keyAlias = uploadProperties.getProperty("keyAlias")
            keyPassword = uploadProperties.getProperty("keyPassword")
        }
        buildTypes.getByName("release").signingConfig = signingConfigs.getByName("upload")
    }

    buildTypes.getByName("release").apply {
        isMinifyEnabled = true
        proguardFiles(getDefaultProguardFile("proguard-android-optimize.txt"), "proguard-rules.pro")
    }

    buildTypes.getByName("debug").applicationIdSuffix =
        providers.gradleProperty("mousseDebugApplicationIdSuffix").orNull

    sourceSets.getByName("main").assets.srcDir("../../assets")
    // Demo fixtures ship in debug builds only (docs/agent-ui-loop.md).
    sourceSets.getByName("debug").assets.srcDir("../../fixtures")

    buildFeatures {
        compose = true
        buildConfig = true
    }
    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }

    sourceSets["main"].apply {
        jniLibs.srcDir(layout.buildDirectory.dir("rust/jniLibs"))
        java.srcDir(layout.buildDirectory.dir("rust/kotlin"))
    }
}

kotlin {
    compilerOptions { jvmTarget.set(JvmTarget.JVM_17) }
}

// Keep the JVM verifier paired with the version used by the Rust library.
val verifierVersion = Regex("""name = "rustls-platform-verifier-android"\r?\nversion = "([^"]+)"""")
    .find(file("../../core/Cargo.lock").readText())?.groupValues?.get(1)
    ?: error("Android platform verifier is missing from Cargo.lock")

dependencies {
    implementation("org.rustls:rustls-platform-verifier:$verifierVersion")
    implementation("androidx.activity:activity-compose:1.10.1")
    implementation("com.journeyapps:zxing-android-embedded:4.3.0")
    implementation("androidx.compose.material3:material3:1.3.2")
    implementation("net.java.dev.jna:jna:5.18.1@aar")
    implementation("org.jetbrains.kotlinx:kotlinx-coroutines-android:1.10.2")
    testImplementation("junit:junit:4.13.2")
}
