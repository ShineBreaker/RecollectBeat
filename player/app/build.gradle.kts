plugins {
    alias(libs.plugins.android.application)
    alias(libs.plugins.kotlin.compose)
}

android {
    namespace = "io.recollectbeat.player"
    // material3 1.5 要求 compileSdk >= 37；targetSdk 保持 36，只升编译面
    compileSdk {
        version =
            release(37) {
                minorApiLevel = 2
            }
    }

    defaultConfig {
        applicationId = "io.recollectbeat.player"
        // 2026-12-01 决定：minSdk 31（NDK 纳秒输入时间戳走 AMotionEvent_fromJava）
        minSdk = 31
        targetSdk = 36
        versionCode = 1
        versionName = "0.1.0"
    }

    buildTypes {
        release {
            isMinifyEnabled = false
        }
        debug {
            isMinifyEnabled = false
        }
    }

    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_25
        targetCompatibility = JavaVersion.VERSION_25
    }

    buildFeatures {
        compose = true
        buildConfig = false
    }

    packaging {
        resources {
            excludes += "/META-INF/{AL2.0,LGPL2.1}"
        }
    }
}

/** Runs scripts/build-rust.sh; its output directory is wired into jniLibs through the Variant API. */
abstract class BuildRustTask : Exec() {
    @get:OutputDirectory
    abstract val outputDir: DirectoryProperty

    /** Cargo workspace sources: without these the task would look up to date whenever the .so files exist. */
    @get:InputFiles
    abstract val rustInputs: ConfigurableFileCollection

    init {
        group = "build"
        description = "Builds crates/rbandroid into app/build/generated/jniLibs via scripts/build-rust.sh"
    }
}

// Runs before every Android build; -PskipRust=true reuses the previous output.
val buildRust =
    tasks.register<BuildRustTask>("buildRust") {
        outputDir.set(layout.buildDirectory.dir("generated/jniLibs"))
        rustInputs.from(
            rootProject.file("../Cargo.toml"),
            rootProject.file("../Cargo.lock"),
            rootProject.file("../crates"),
        )
        workingDir = rootProject.projectDir
        commandLine(rootProject.file("scripts/build-rust.sh").absolutePath)
        onlyIf {
            val skip = project.hasProperty("skipRust")
            if (skip) {
                logger.lifecycle("buildRust skipped (-PskipRust=true)")
            }
            !skip
        }
    }

androidComponents {
    onVariants { variant ->
        variant.sources.jniLibs?.addGeneratedSourceDirectory(buildRust, BuildRustTask::outputDir)
    }
}

dependencies {
    implementation(libs.androidx.core.ktx)
    implementation(libs.androidx.lifecycle.runtime.ktx)
    implementation(libs.androidx.lifecycle.runtime.compose)
    implementation(libs.androidx.activity.compose)

    implementation(platform(libs.androidx.compose.bom))
    implementation(libs.androidx.ui)
    implementation(libs.androidx.ui.graphics)
    implementation(libs.androidx.ui.tooling.preview)
    implementation(libs.androidx.material3)
    implementation(libs.androidx.material.icons.extended)
    debugImplementation(libs.androidx.ui.tooling)
}
