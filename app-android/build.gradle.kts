buildscript {
    dependencies {
        // AGP ships its own Kotlin. This selects the version pinned in the catalog.
        classpath(libs.kotlin.gradle.plugin)
    }
}

plugins {
    alias(libs.plugins.android.application) apply false
    alias(libs.plugins.kotlin.compose) apply false
}
