plugins {
    id("com.android.application")
}

android {
    namespace = "dev.soletrando.android"
    compileSdk = 36

    defaultConfig {
        applicationId = "dev.soletrando.android"
        minSdk = 33
        targetSdk = 35
        versionCode = providers.gradleProperty("soletrandoVersionCode").orNull?.toInt() ?: 1
        versionName = providers.gradleProperty("soletrandoVersion").orNull ?: "0.0.1"
    }

    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }
}

dependencies {
    implementation("com.google.android.gms:play-services-code-scanner:16.1.0")
    implementation("com.squareup.okhttp3:okhttp:4.12.0")
    testImplementation("com.squareup.okhttp3:mockwebserver:4.12.0")
    testImplementation("junit:junit:4.13.2")
    testImplementation("org.json:json:20240303")
}
