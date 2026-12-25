plugins {
    id("com.android.application")
}

// Plays a browser for the tests of Vault. It is never given to anybody.
android {
    namespace = "com.goreecloud.vault.madeup"
    compileSdk { version = release(37) { minorApiLevel = 1 } }
    defaultConfig {
        minSdk = 34
        targetSdk = 37
        versionCode = 1
        versionName = "0"
    }
    flavorDimensions += "who"
    productFlavors {
        // Vault believes this one if it was signed with the same key as Vault itself.
        create("known") { applicationId = "com.goreecloud.vault.madeup.browser" }
        create("stranger") { applicationId = "com.goreecloud.vault.madeup.stranger" }
    }
    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }
}

kotlin {
    compilerOptions {
        jvmTarget.set(org.jetbrains.kotlin.gradle.dsl.JvmTarget.JVM_17)
        allWarningsAsErrors.set(true)
    }
}

dependencies {
    implementation("androidx.credentials:credentials:1.6.0")
    implementation("androidx.webkit:webkit:1.17.1")
}
