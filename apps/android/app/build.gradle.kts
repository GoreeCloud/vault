plugins {
    id("com.android.application")
    id("org.jetbrains.kotlin.plugin.compose")
}

// GitHub counts the builds for real phones, so that a newer one always replaces an older one.
val phoneBuild = (findProperty("vaultBuild") as String?)?.toInt() ?: 1

android {
    namespace = "com.goreecloud.vault"
    compileSdk { version = release(37) { minorApiLevel = 1 } }
    defaultConfig {
        // A preview is an app of its own. The real one will not find its files.
        applicationId = "com.goreecloud.vault.preview"
        minSdk = 30
        targetSdk = 37
        versionCode = phoneBuild
        versionName = "0.0.0-preview.$phoneBuild"
    }
    // The phone workflow builds both supported ABIs for full lint qualification.
    // Only the ARM64 output is checked and kept for signing; ordinary debug builds
    // remain unchanged. No signing configuration or lint exemption is introduced.
    splits {
        abi {
            isEnable = project.hasProperty("vaultBuild")
            if (isEnable) {
                reset()
                include("arm64-v8a", "x86_64")
                isUniversalApk = false
            }
        }
    }
    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }
    buildFeatures {
        buildConfig = true
        compose = true
    }
    lint {
        warningsAsErrors = true
        // Versions are pinned, and changed only on purpose.
        disable += listOf("AndroidGradlePluginVersion", "GradleDependency", "NewerVersionAvailable")
        // It wants a part of Google Play for older phones. Vault answers websites without it.
        disable += "CredentialDependency"
    }
}

kotlin {
    compilerOptions {
        jvmTarget.set(org.jetbrains.kotlin.gradle.dsl.JvmTarget.JVM_17)
        allWarningsAsErrors.set(true)
    }
}

// Without its Rust part the app would build, and end as soon as it starts.
val needsVault = tasks.register("needsVault") {
    val parts = listOf("arm64-v8a", "x86_64").map { layout.projectDirectory.file("src/main/jniLibs/$it/libvault_bridge.so").asFile }
    doLast { check(parts.all { it.isFile }) { "Run native.sh first." } }
}
tasks.named("preBuild") { dependsOn(needsVault) }

dependencies {
    implementation("androidx.activity:activity-compose:1.13.1")
    implementation("androidx.compose.ui:ui:1.13.1")
    implementation("androidx.compose.foundation:foundation:1.13.1")
    // The form in which Android passes on what a website asks, and nothing of Google Play.
    implementation("androidx.credentials:credentials:1.6.0") {
        // Android itself checks the finger here. This would only add old parts and a permission.
        exclude(group = "androidx.biometric")
    }
}
