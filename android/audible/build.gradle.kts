import org.gradle.process.ExecOperations

plugins {
    alias(libs.plugins.android.library)
    alias(libs.plugins.kotlin.serialization)
}

android {
    namespace = "io.github.hkvk.unabridged.audible"
    compileSdk {
        version = release(37) { minorApiLevel = 2 }
    }
    ndkVersion = "27.3.13750724"

    defaultConfig {
        minSdk = 26
        testInstrumentationRunner = "androidx.test.runner.AndroidJUnitRunner"
        consumerProguardFiles("consumer-rules.pro")
    }

    // The answers recorded for the Rust client's own tests.
    sourceSets["androidTest"].assets.directories +=
        listOf("../../crates/audible/tests/fixtures", "../../crates/audible-android/tests/fixtures")

    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }
}

/** Cargo keeps one set of build files, so the variants take turns. */
abstract class CargoTurn : BuildService<BuildServiceParameters.None>

/** Builds the Rust library, then writes the Kotlin that calls it. */
@CacheableTask
abstract class BuildBridge @Inject constructor(private val exec: ExecOperations) : DefaultTask() {
    @get:InputFiles
    @get:PathSensitive(PathSensitivity.RELATIVE)
    abstract val sources: ConfigurableFileCollection

    @get:Input
    abstract val features: ListProperty<String>

    @get:Input
    abstract val abi: Property<String>

    @get:Input
    abstract val ndkVersion: Property<String>

    @get:Internal
    abstract val repository: DirectoryProperty

    @get:Internal
    abstract val ndk: DirectoryProperty

    @get:OutputDirectory
    abstract val libraries: DirectoryProperty

    @get:OutputDirectory
    abstract val kotlin: DirectoryProperty

    @TaskAction
    fun build() {
        val output = libraries.get().asFile
        cargo(
            listOf("ndk", "-t", abi.get(), "-P", "26", "-o", output.path) +
                listOf("build", "--locked", "-p", "audible-android", "--profile", "android") +
                listOf("--features", features.get().joinToString(",")),
        )
        cargo(
            listOf("run", "--locked", "-p", "audible-android", "--features", "bindgen", "--bin", "uniffi-bindgen", "--") +
                listOf("generate", "--library", output.resolve("${abi.get()}/libaudible_android.so").path) +
                listOf("--language", "kotlin", "--no-format", "--metadata-no-deps") +
                listOf("--out-dir", kotlin.get().asFile.path),
        )
    }

    private fun cargo(arguments: List<String>) {
        // Android Studio doesn't start with the shell's PATH.
        val installed = File(System.getProperty("user.home"), ".cargo/bin/cargo")
        exec.exec {
            workingDir = repository.get().asFile
            environment("CARGO_TARGET_DIR", workingDir.resolve("target/audible-android"))
            environment("ANDROID_NDK_HOME", ndk.get().asFile.path)
            commandLine(listOf(if (installed.exists()) installed.path else "cargo") + arguments)
        }
    }
}

val cargoTurn = gradle.sharedServices.registerIfAbsent("cargoTurn", CargoTurn::class) { maxParallelUsages = 1 }

androidComponents {
    onVariants { variant ->
        val name = variant.name.replaceFirstChar(Char::uppercase)
        val bridge = tasks.register<BuildBridge>("build${name}Bridge") {
            val root = rootProject.layout.projectDirectory.dir("..")
            repository = root
            ndk = sdkComponents.ndkDirectory
            ndkVersion = android.ndkVersion
            abi = providers.gradleProperty("abi").orElse("arm64-v8a")
            features = if (variant.buildType == "debug") listOf("mock-server") else emptyList()
            sources.from(
                listOf("audible", "audible-android", "discord", "model", "reading-log").map { root.dir("crates/$it").asFileTree.matching { exclude("target") } },
                listOf("Cargo.toml", "Cargo.lock", "rust-toolchain.toml", ".cargo/config.toml").map(root::file),
            )
            usesService(cargoTurn)
        }
        variant.sources.jniLibs?.addGeneratedSourceDirectory(bridge, BuildBridge::libraries)
        variant.sources.kotlin?.addGeneratedSourceDirectory(bridge, BuildBridge::kotlin)
    }
}

dependencies {
    implementation(libs.browser)
    implementation(libs.core.ktx)
    implementation(libs.coroutines.android)
    implementation(libs.media3.datasource)
    implementation(libs.serialization.json)
    implementation(variantOf(libs.jna) { artifactType("aar") })

    testImplementation(libs.junit)
    testImplementation(libs.coroutines.test)

    androidTestImplementation(libs.androidx.test.runner)
    androidTestImplementation(libs.androidx.test.junit)
    androidTestImplementation(libs.mockwebserver)
}
