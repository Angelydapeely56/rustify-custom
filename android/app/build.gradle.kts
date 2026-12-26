import javax.inject.Inject
import org.gradle.process.ExecOperations

plugins {
    id("com.android.application")
    id("org.jetbrains.kotlin.plugin.compose")
    id("org.jetbrains.kotlin.plugin.serialization")
}

val repo = rootDir.parentFile
/** The version of the whole workspace, so a release raises it in one place. */
val appVersion = Regex("""\[workspace\.package]\s+version = "([^"]+)"""")
    .find(repo.resolve("Cargo.toml").readText())!!.groupValues[1]
val rustAbis = (findProperty("mystify.abis") as String? ?: "arm64-v8a,armeabi-v7a,x86_64").split(",")
val keystore: String? = System.getenv("MYSTIFY_KEYSTORE")

android {
    namespace = "app.mystify.android"
    compileSdk { version = release(37) { minorApiLevel = 2 } }
    ndkVersion = "27.2.12479018"

    defaultConfig {
        applicationId = "app.mystify.android"
        minSdk = 26
        targetSdk = 36
        versionName = appVersion
        versionCode = appVersion.split(".").fold(0) { code, part -> code * 1000 + part.toInt() }
        ndk { abiFilters += rustAbis }
    }
    signingConfigs {
        if (keystore != null) create("release") {
            storeFile = file(keystore)
            storePassword = System.getenv("MYSTIFY_KEYSTORE_PASSWORD")
            keyAlias = System.getenv("MYSTIFY_KEY_ALIAS")
            keyPassword = System.getenv("MYSTIFY_KEY_PASSWORD")
        }
    }
    buildTypes {
        release {
            isMinifyEnabled = true
            isShrinkResources = true
            proguardFiles(getDefaultProguardFile("proguard-android-optimize.txt"), "proguard-rules.pro")
            // Without a key of your own the APK installs, but only over one from the same computer.
            signingConfig = signingConfigs.getByName(if (keystore != null) "release" else "debug")
        }
    }
    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }
    buildFeatures { compose = true }
    testOptions.unitTests {
        isIncludeAndroidResources = true
        all {
            it.systemProperty("robolectric.graphicsMode", "NATIVE")
            it.systemProperty("robolectric.pixelCopyRenderMode", "hardware")
            it.systemProperty("roborazzi.test.record", "true")
            it.maxHeapSize = "3g"
        }
    }
}

/** Builds `crates/mystify-mobile` for every ABI with cargo-ndk. */
abstract class BuildRust @Inject constructor(private val run: ExecOperations) : DefaultTask() {
    @get:InputFiles @get:PathSensitive(PathSensitivity.RELATIVE) abstract val sources: ConfigurableFileCollection
    @get:Input abstract val abis: ListProperty<String>
    @get:Internal abstract val workspace: DirectoryProperty
    @get:Internal abstract val ndk: DirectoryProperty
    @get:OutputDirectory abstract val out: DirectoryProperty

    @TaskAction
    fun build() {
        out.get().asFile.deleteRecursively()
        run.exec {
            workingDir = workspace.get().asFile
            environment("ANDROID_NDK_HOME", ndk.get().asFile.path)
            commandLine(
                listOf("cargo", "ndk") + abis.get().flatMap { listOf("-t", it) } +
                    listOf("-P", "26", "-o", out.get().asFile.path, "build", "--release", "--locked", "-p", "mystify-mobile"),
            )
        }
    }
}

androidComponents {
    onVariants { variant ->
        val rust = tasks.register<BuildRust>("buildRust${variant.name.replaceFirstChar(Char::uppercase)}") {
            sources.from(
                fileTree(repo.resolve("crates")) {
                    include("mystify-core/**", "mystify-mobile/**", "mystify-proto/**", "mystify/src/connect/wire.proto")
                },
                repo.resolve("Cargo.toml"), repo.resolve("Cargo.lock"),
            )
            abis = rustAbis
            workspace = repo
            ndk = sdkComponents.ndkDirectory
        }
        variant.sources.jniLibs?.addGeneratedSourceDirectory(rust, BuildRust::out)
    }
}

dependencies {
    implementation(platform("androidx.compose:compose-bom:2026.12.00"))
    implementation("androidx.compose.material3:material3")
    implementation("androidx.compose.ui:ui")
    implementation("androidx.compose.material:material-icons-extended:1.7.8")
    implementation("androidx.activity:activity-compose:1.13.1")
    implementation("androidx.browser:browser:1.10.0")
    implementation("androidx.lifecycle:lifecycle-viewmodel-compose:2.11.1")
    implementation("androidx.lifecycle:lifecycle-runtime-compose:2.11.1")
    implementation("androidx.media3:media3-exoplayer:1.11.2")
    implementation("androidx.media3:media3-session:1.11.2")
    implementation("io.coil-kt.coil3:coil-compose:3.7.0")
    implementation("io.coil-kt.coil3:coil-network-okhttp:3.7.0")
    implementation("io.github.kyant0:backdrop:2.0.2")
    implementation("org.jetbrains.kotlinx:kotlinx-serialization-json:1.9.0")

    testImplementation("junit:junit:4.13.2")
    testImplementation("org.robolectric:robolectric:4.18.1")
    testImplementation("org.jetbrains.kotlinx:kotlinx-coroutines-test:1.10.2")
    testImplementation("androidx.compose.ui:ui-test-junit4")
    testImplementation("io.github.takahirom.roborazzi:roborazzi:1.84.0")
    testImplementation("io.github.takahirom.roborazzi:roborazzi-compose:1.84.0")
    debugImplementation("androidx.compose.ui:ui-test-manifest")
}
