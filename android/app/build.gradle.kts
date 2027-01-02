import java.util.Properties

plugins {
    alias(libs.plugins.android.application)
    alias(libs.plugins.kotlin.compose)
    alias(libs.plugins.kotlin.serialization)
}

// -Pabi=armeabi-v7a builds for older phones that run 32-bit Android.
val phoneAbi = providers.gradleProperty("abi").getOrElse("arm64-v8a")

val releaseKeystore = Properties().apply {
    val file = rootProject.file("keystore.properties")
    if (file.isFile) file.inputStream().use(::load)
}

fun signingValue(property: String, env: String): String? =
    releaseKeystore.getProperty(property)?.takeIf { it.isNotBlank() }
        ?: providers.environmentVariable(env).orNull?.takeIf { it.isNotBlank() }

val appVersionName: String =
    providers.gradleProperty("versionName").orNull
        ?: providers.environmentVariable("UNABRIDGED_VERSION_NAME").orNull?.takeIf { it.isNotBlank() }
        ?: "0.2.2"

val appVersionCode: Int =
    (providers.gradleProperty("versionCode").orNull
        ?: providers.environmentVariable("UNABRIDGED_VERSION_CODE").orNull)?.toIntOrNull()
        ?: 2002

val defaultUpdateFeed = "https://api.github.com/repos/hk-vk/unabridged/releases?per_page=100"
val localUpdateFeed = providers.gradleProperty("updateFeed").orNull?.takeIf { it.isNotBlank() } ?: defaultUpdateFeed

// The app's public id at hardcover.app, from https://hardcover.app/account/developer-apps. No secret. Without one the app
// doesn't offer Hardcover.
val hardcoverClientId: String =
    providers.gradleProperty("hardcoverClientId").orNull?.takeIf { it.isNotBlank() }
        ?: providers.environmentVariable("UNABRIDGED_HARDCOVER_CLIENT_ID").orNull?.takeIf { it.isNotBlank() }
        ?: ""

fun String.asBuildConfigString() = "\"" + replace("\\", "\\\\").replace("\"", "\\\"") + "\""

android {
    namespace = "io.github.hkvk.unabridged"
    compileSdk {
        version = release(37) { minorApiLevel = 2 }
    }

    defaultConfig {
        applicationId = "io.github.hkvk.unabridged"
        minSdk = 26
        targetSdk = 36
        versionCode = appVersionCode
        versionName = appVersionName
        testInstrumentationRunner = "androidx.test.runner.AndroidJUnitRunner"
        ndk { abiFilters += phoneAbi }
        buildConfigField("String", "UPDATE_FEED", defaultUpdateFeed.asBuildConfigString())
        buildConfigField("boolean", "ALLOW_LOCAL_UPDATE_FEED", "false")
        buildConfigField("String", "HARDCOVER_CLIENT_ID", hardcoverClientId.asBuildConfigString())
        // Off until literal.club agrees to people signing in to it here with their password.
        // -PofferLiteral=true shows it in a build to try it with.
        buildConfigField("boolean", "OFFER_LITERAL", (providers.gradleProperty("offerLiteral").orNull == "true").toString())
        // Off until books in BookOrbit can be played here too. -PofferBookOrbit=true shows it in a build to try it with.
        buildConfigField("boolean", "OFFER_BOOKORBIT", (providers.gradleProperty("offerBookOrbit").orNull == "true").toString())
    }

    signingConfigs {
        val storePath = signingValue("storeFile", "ANDROID_KEYSTORE_PATH")
        val storePassword = signingValue("storePassword", "ANDROID_KEYSTORE_PASSWORD")
        val keyAlias = signingValue("keyAlias", "ANDROID_KEY_ALIAS")
        val keyPassword = signingValue("keyPassword", "ANDROID_KEY_PASSWORD")
        if (storePath != null && storePassword != null && keyAlias != null && keyPassword != null) {
            create("release") {
                storeFile = rootProject.file(storePath)
                this.storePassword = storePassword
                this.keyAlias = keyAlias
                this.keyPassword = keyPassword
                enableV1Signing = false
                enableV2Signing = true
                enableV3Signing = true
            }
        }
    }

    buildFeatures {
        buildConfig = true
    }

    buildTypes {
        debug {
            applicationIdSuffix = ".dev"
            versionNameSuffix = "-dev"
            buildConfigField("String", "UPDATE_FEED", localUpdateFeed.asBuildConfigString())
            buildConfigField("boolean", "ALLOW_LOCAL_UPDATE_FEED", "true")
        }
        release {
            isMinifyEnabled = true
            isShrinkResources = true
            proguardFiles(getDefaultProguardFile("proguard-android-optimize.txt"))
            signingConfigs.findByName("release")?.let { signingConfig = it }
            buildConfigField("String", "UPDATE_FEED", defaultUpdateFeed.asBuildConfigString())
            buildConfigField("boolean", "ALLOW_LOCAL_UPDATE_FEED", "false")
        }
        // The release build with the local debug key, so it installs on a phone.
        create("preview") {
            initWith(getByName("release"))
            signingConfig = signingConfigs.getByName("debug")
            matchingFallbacks += "release"
            buildConfigField("String", "UPDATE_FEED", localUpdateFeed.asBuildConfigString())
            buildConfigField("boolean", "ALLOW_LOCAL_UPDATE_FEED", "true")
        }
    }

    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }

    packaging {
        resources.excludes += "/META-INF/{AL2.0,LGPL2.1}"
    }
}

kotlin {
    compilerOptions {
        optIn.add("androidx.media3.common.util.UnstableApi")
    }
}

dependencies {
    implementation(project(":audible"))
    implementation(project(":audiobookshelf"))
    implementation(project(":readalong"))
    implementation(platform(libs.compose.bom))
    implementation(libs.compose.foundation)
    implementation(libs.compose.ui)
    implementation(libs.activity.compose)
    implementation(libs.core.ktx)
    implementation(libs.core.splashscreen)
    implementation(libs.lifecycle.runtime.compose)
    implementation(libs.media3.exoplayer)
    implementation(libs.media3.inspector)
    implementation(libs.media3.session)
    implementation(libs.backdrop)
    implementation(libs.serialization.json)
    implementation(libs.coroutines.guava)

    testImplementation(libs.junit)
    testImplementation(libs.coroutines.test)

    androidTestImplementation(platform(libs.compose.bom))
    androidTestImplementation(libs.compose.ui.test.junit4)
    androidTestImplementation(libs.androidx.test.runner)
    androidTestImplementation(libs.androidx.test.junit)
    debugImplementation(libs.compose.ui.test.manifest)
}
