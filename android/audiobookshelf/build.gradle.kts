import org.gradle.process.ExecOperations

plugins {
    alias(libs.plugins.android.library)
    alias(libs.plugins.kotlin.serialization)
}

android {
    namespace = "io.github.hkvk.unabridged.audiobookshelf"
    compileSdk {
        version = release(37) { minorApiLevel = 2 }
    }
    ndkVersion = "27.3.13750724"

    defaultConfig {
        minSdk = 26
        testInstrumentationRunner = "androidx.test.runner.AndroidJUnitRunner"
        consumerProguardFiles("consumer-rules.pro")
    }

    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }
}

/** Cargo keeps one set of build files, so the variants take turns. */
abstract class AbsCargoTurn : BuildService<BuildServiceParameters.None>

/** Builds the Audiobookshelf Rust library, then writes the Kotlin bindings. */
@CacheableTask
abstract class BuildAbsBridge @Inject constructor(private val exec: ExecOperations) : DefaultTask() {
    @get:InputFiles
    @get:PathSensitive(PathSensitivity.RELATIVE)
    abstract val sources: ConfigurableFileCollection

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
                listOf("build", "--locked", "-p", "audiobookshelf", "--profile", "android"),
        )
        cargo(
            listOf("run", "--locked", "-p", "audiobookshelf", "--features", "bindgen", "--bin", "abs-uniffi-bindgen", "--") +
                listOf("generate", "--library", output.resolve("${abi.get()}/libaudiobookshelf.so").path) +
                listOf("--language", "kotlin", "--no-format", "--metadata-no-deps") +
                listOf("--out-dir", kotlin.get().asFile.path),
        )
    }

    private fun cargo(arguments: List<String>) {
        val installed = File(System.getProperty("user.home"), ".cargo/bin/cargo")
        exec.exec {
            workingDir = repository.get().asFile
            // Share target/audible-android with the audible bridge so common Rust
            // crates (tokio, reqwest, rustls, uniffi, serde) compile once and are
            // cached together in CI. Cargo's build-dir file lock serializes safely.
            environment("CARGO_TARGET_DIR", workingDir.resolve("target/audible-android"))
            environment("ANDROID_NDK_HOME", ndk.get().asFile.path)
            commandLine(listOf(if (installed.exists()) installed.path else "cargo") + arguments)
        }
    }
}

val absCargoTurn = gradle.sharedServices.registerIfAbsent("absCargoTurn", AbsCargoTurn::class) { maxParallelUsages = 1 }

androidComponents {
    onVariants { variant ->
        val name = variant.name.replaceFirstChar(Char::uppercase)
        val bridge = tasks.register<BuildAbsBridge>("build${name}AbsBridge") {
            val root = rootProject.layout.projectDirectory.dir("..")
            repository = root
            ndk = sdkComponents.ndkDirectory
            ndkVersion = android.ndkVersion
            abi = providers.gradleProperty("abi").orElse("arm64-v8a")
            sources.from(
                listOf("audiobookshelf").map { root.dir("crates/$it").asFileTree.matching { exclude("target") } },
                listOf("Cargo.toml", "Cargo.lock", "rust-toolchain.toml", ".cargo/config.toml").map(root::file),
            )
            usesService(absCargoTurn)
        }
        variant.sources.jniLibs?.addGeneratedSourceDirectory(bridge, BuildAbsBridge::libraries)
        variant.sources.kotlin?.addGeneratedSourceDirectory(bridge, BuildAbsBridge::kotlin)
    }
}

dependencies {
    implementation(libs.core.ktx)
    implementation(libs.coroutines.android)
    implementation(libs.media3.datasource)
    implementation(libs.serialization.json)
    implementation(variantOf(libs.jna) { artifactType("aar") })

    testImplementation(libs.junit)
    testImplementation(libs.coroutines.test)
}
