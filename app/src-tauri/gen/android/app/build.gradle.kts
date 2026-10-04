import java.util.Properties

plugins {
    id("com.android.application")
    id("org.jetbrains.kotlin.android")
    id("rust")
}

val tauriProperties = Properties().apply {
    val propFile = file("tauri.properties")
    if (propFile.exists()) {
        propFile.inputStream().use { load(it) }
    }
}

val keystoreProperties = Properties().apply {
    val propFile = file("../keystore.properties")
    if (propFile.exists()) {
        propFile.inputStream().use { load(it) }
    }
}

android {
    signingConfigs {
        create("release") {
            if (keystoreProperties.containsKey("storeFile")) {
                keyAlias = keystoreProperties["keyAlias"] as String
                keyPassword = keystoreProperties["keyPassword"] as String
                storeFile = file(keystoreProperties["storeFile"] as String)
                storePassword = keystoreProperties["storePassword"] as String
            }
        }
    }
    compileSdk = 36
    // AGP only strips release .so debug info when it can find an NDK — same pin
    // as scripts/app.nu; the full symbols stay on disk for symbolization.
    ndkVersion = "27.2.12479018"
    namespace = "dev.talebox.app"
    defaultConfig {
        manifestPlaceholders["usesCleartextTraffic"] = "false"
        applicationId = "dev.talebox.app"
        minSdk = 24
        targetSdk = 36
        versionCode = tauriProperties.getProperty("tauri.android.versionCode", "1").toInt()
        versionName = tauriProperties.getProperty("tauri.android.versionName", "1.0")
    }
    buildTypes {
        getByName("debug") {
            manifestPlaceholders["usesCleartextTraffic"] = "true"
            isDebuggable = true
            isJniDebuggable = true
            isMinifyEnabled = false
            packaging {                jniLibs.keepDebugSymbols.add("*/arm64-v8a/*.so")
                jniLibs.keepDebugSymbols.add("*/armeabi-v7a/*.so")
                jniLibs.keepDebugSymbols.add("*/x86/*.so")
                jniLibs.keepDebugSymbols.add("*/x86_64/*.so")
            }
        }
        getByName("release") {
            if (keystoreProperties.containsKey("storeFile")) {
                signingConfig = signingConfigs.getByName("release")
            }
            isMinifyEnabled = true
            proguardFiles(
                *fileTree(".") { include("**/*.pro") }
                    .plus(getDefaultProguardFile("proguard-android-optimize.txt"))
                    .toList().toTypedArray()
            )
        }
    }
    kotlinOptions {
        jvmTarget = "1.8"
    }
    buildFeatures {
        buildConfig = true
    }
}

rust {
    rootDirRel = "../../../"
}

dependencies {
    // The doorbell's other half: UnifiedPush, the de-googled lane
    // (docs/notifications.md). The connector ships its own receiver, the
    // <queries> that let it see a distributor at all, and the WAKE_LOCK it
    // holds while delivering — so our manifest only declares the service.
    // Its kotlin-stdlib is what pins the Kotlin plugin in the root
    // build.gradle.kts; the two move together.
    implementation("org.unifiedpush.android:connector:3.3.5")
    // The QR scan door (`commands::scan`). `barcode-scanning` is ML Kit's
    // *bundled* flavour: the detector and its model are linked into this APK
    // and inference runs on-device, so the app needs the Play services *app*
    // for nothing — unlike `play-services-code-scanner`, which asked the
    // phone's Play services to run the scan on the far side of an Intent.
    // ML Kit is still *Google code* (its public API returns
    // `com.google.android.gms.tasks.Task`), and the resolved graph names
    // four `com.google.android.gms:*` libraries we ship — see app/readme.md,
    // "The scanner". The detector has no UI: the camera loop is ours below.
    implementation("com.google.mlkit:barcode-scanning:17.3.0")
    // Our half of the camera: CameraX binds the back camera to the scan
    // activity's lifecycle, `camera-view`'s LifecycleCameraController drives
    // preview plus the frame loop, `camera-camera2` is the implementation.
    // ML Kit turns one frame into barcodes; the preview, the loop and the
    // runtime permission are ours (`QrScanActivity.kt`).
    val cameraxVersion = "1.4.2"
    implementation("androidx.camera:camera-core:$cameraxVersion")
    implementation("androidx.camera:camera-camera2:$cameraxVersion")
    implementation("androidx.camera:camera-lifecycle:$cameraxVersion")
    implementation("androidx.camera:camera-view:$cameraxVersion")
    implementation("androidx.webkit:webkit:1.14.0")
    implementation("androidx.appcompat:appcompat:1.7.1")
    implementation("androidx.activity:activity-ktx:1.10.1")
    implementation("com.google.android.material:material:1.12.0")
    testImplementation("junit:junit:4.13.2")
    androidTestImplementation("androidx.test.ext:junit:1.1.4")
    androidTestImplementation("androidx.test.espresso:espresso-core:3.5.0")
}

apply(from = "tauri.build.gradle.kts")