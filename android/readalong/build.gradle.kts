import org.gradle.process.ExecOperations

plugins {
    alias(libs.plugins.android.library)
    alias(libs.plugins.kotlin.serialization)
}

android {
    namespace = "io.github.hkvk.unabridged.readalong.engine"
    compileSdk {
        version = release(37) { minorApiLevel = 2 }
    }
    ndkVersion = "27.3.13750724"

    defaultConfig {
        minSdk = 26
        testInstrumentationRunner = "androidx.test.runner.AndroidJUnitRunner"
        ndk { abiFilters += providers.gradleProperty("abi").getOrElse("arm64-v8a") }
        externalNativeBuild.cmake {
            arguments += listOf("-DANDROID_STL=c++_static", "-DANDROID_SUPPORT_FLEXIBLE_PAGE_SIZES=ON")
        }
    }

    externalNativeBuild.cmake {
        path = file("src/main/cpp/CMakeLists.txt")
        version = "3.22.1"
    }

    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }
}

/** Cargo keeps one set of build files, so the variants take turns. */
abstract class SpeechCargoTurn : BuildService<BuildServiceParameters.None>

/** Builds the Rust library that reads language packs, which desktop uses too. */
@CacheableTask
abstract class BuildSpeechLibrary @Inject constructor(private val exec: ExecOperations) : DefaultTask() {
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

    @TaskAction
    fun build() {
        val installed = File(System.getProperty("user.home"), ".cargo/bin/cargo")
        exec.exec {
            workingDir = repository.get().asFile
            // The same folder as the other Rust libraries, so CI caches them together.
            environment("CARGO_TARGET_DIR", workingDir.resolve("target/audible-android"))
            environment("ANDROID_NDK_HOME", ndk.get().asFile.path)
            commandLine(
                listOf(if (installed.exists()) installed.path else "cargo", "ndk", "-t", abi.get(), "-P", "26") +
                    listOf("-o", libraries.get().asFile.path, "build", "--locked", "-p", "speech", "--profile", "android"),
            )
        }
    }
}

val speechCargoTurn = gradle.sharedServices.registerIfAbsent("speechCargoTurn", SpeechCargoTurn::class) { maxParallelUsages = 1 }

androidComponents {
    onVariants { variant ->
        val name = variant.name.replaceFirstChar(Char::uppercase)
        val library = tasks.register<BuildSpeechLibrary>("build${name}SpeechLibrary") {
            val root = rootProject.layout.projectDirectory.dir("..")
            repository = root
            ndk = sdkComponents.ndkDirectory
            ndkVersion = android.ndkVersion
            abi = providers.gradleProperty("abi").orElse("arm64-v8a")
            sources.from(
                listOf("speech", "tinyasr").map { root.dir("crates/$it").asFileTree.matching { exclude("target") } },
                listOf("Cargo.toml", "Cargo.lock", "rust-toolchain.toml", ".cargo/config.toml").map(root::file),
            )
            usesService(speechCargoTurn)
        }
        variant.sources.jniLibs?.addGeneratedSourceDirectory(library, BuildSpeechLibrary::libraries)
    }
}

dependencies {
    api(libs.media3.inspector)
    implementation(libs.coroutines.android)
    implementation(libs.serialization.json)

    testImplementation(libs.junit)
    testImplementation(libs.coroutines.test)

    androidTestImplementation(libs.androidx.test.runner)
    androidTestImplementation(libs.androidx.test.junit)
    androidTestImplementation(libs.core.ktx)
}
