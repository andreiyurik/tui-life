import com.android.build.api.variant.ApplicationVariant
import java.util.Properties

plugins {
    alias(libs.plugins.android.application)
    alias(libs.plugins.kotlin.compose)
}

val rustWorkspace = rootProject.layout.projectDirectory.dir("..")
val rustOutput = rootProject.layout.buildDirectory.dir("rust")
val oldestAndroid = 28
val repository: File = rustWorkspace.asFile.canonicalFile

fun File.keptOutside(): File = also { secret ->
    require(secret.isAbsolute && secret.isFile) { "Signing needs the full path of a file: $secret" }
    require(!secret.canonicalFile.startsWith(repository)) { "Keep the signing key outside the repository: $secret" }
}

val permanentKey: File? = providers.gradleProperty("life.signing").orElse(providers.environmentVariable("LIFE_SIGNING"))
    .orNull?.let { File(it).keptOutside() }

android {
    namespace = "app.life.panel"
    compileSdk {
        version = release(37) {
            minorApiLevel = 2
        }
    }
    ndkVersion = "28.2.13676358"

    defaultConfig {
        applicationId = "app.life.panel"
        minSdk = oldestAndroid
        targetSdk = 37
        versionCode = 1
        versionName = "0.1.0"
        testInstrumentationRunner = "androidx.test.runner.AndroidJUnitRunner"
    }

    androidResources {
        localeFilters += "en"
    }

    signingConfigs {
        permanentKey?.let { file ->
            val words = Properties().apply { file.inputStream().use(::load) }
            create("permanent") {
                storeFile = file.resolveSibling(words.getProperty("storeFile")).keptOutside()
                storePassword = words.getProperty("storePassword")
                keyAlias = words.getProperty("keyAlias")
                keyPassword = words.getProperty("keyPassword")
            }
        }
    }

    buildTypes {
        release {
            isMinifyEnabled = true
            isShrinkResources = true
            proguardFiles(getDefaultProguardFile("proguard-android-optimize.txt"), "proguard-rules.pro")
            signingConfig = signingConfigs.getByName(if (permanentKey == null) "debug" else "permanent")
            ndk {
                abiFilters += Abi.ARM64.folder
            }
        }
    }

    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }

    buildFeatures {
        compose = true
    }

    packaging {
        resources.excludes += "/META-INF/{AL2.0,LGPL2.1}"
    }

    lint {
        warningsAsErrors = true
        checkDependencies = true
        disable += setOf("AndroidGradlePluginVersion", "GradleDependency", "NewerVersionAvailable", "ChromeOsAbiSupport")
    }
}

fun ApplicationVariant.addRustCore() {
    val suffix = name.replaceFirstChar(Char::uppercase)
    val library = tasks.register<BuildRustLibrary>("build${suffix}RustLibrary") {
        workspace = rustWorkspace
        cargoOutput = rustOutput
        ndk = androidComponents.sdkComponents.ndkDirectory
        ndkVersion = android.ndkVersion
        minSdk = oldestAndroid
        optimisesWholeProgram = buildType == "release"
        abis = if (buildType == "release") listOf(Abi.ARM64) else listOf(Abi.ARM64, Abi.X86_64)
        sources.from(
            rustWorkspace.dir("crates/life-core/src"),
            rustWorkspace.dir("crates/life-mobile/src"),
            rustWorkspace.dir("crates/life-sync/src"),
            rustWorkspace.dir("crates/life-tools/src"),
            rustWorkspace.file("crates/life-core/Cargo.toml"),
            rustWorkspace.file("crates/life-mobile/Cargo.toml"),
            rustWorkspace.file("crates/life-sync/Cargo.toml"),
            rustWorkspace.file("crates/life-tools/Cargo.toml"),
            rustWorkspace.file("crates/life-mobile/uniffi.toml"),
            rustWorkspace.file("Cargo.toml"),
            rustWorkspace.file("Cargo.lock"),
        )
    }
    val bindings = tasks.register<GenerateBindings>("generate${suffix}Bindings") {
        workspace = rustWorkspace
        cargoOutput = rustOutput
        libraries = library.flatMap(BuildRustLibrary::libraries)
    }
    sources.jniLibs?.addGeneratedSourceDirectory(library, BuildRustLibrary::libraries)
    sources.kotlin?.addGeneratedSourceDirectory(bindings, GenerateBindings::kotlin)
}

androidComponents {
    onVariants { variant -> variant.addRustCore() }
}

dependencies {
    implementation(platform(libs.compose.bom))
    implementation(libs.compose.ui)
    implementation(libs.compose.foundation)
    implementation(libs.compose.material3)
    implementation(libs.core.ktx)
    implementation(libs.activity.compose)
    implementation(libs.lifecycle.viewmodel)
    implementation(libs.lifecycle.runtime)
    implementation(libs.work.runtime)
    implementation(libs.camera.core)
    implementation(libs.camera.camera2)
    implementation(libs.camera.lifecycle)
    implementation(libs.camera.compose)
    implementation(libs.zxing)
    implementation(libs.coroutines.android)
    implementation(libs.jna) {
        artifact { type = "aar" }
    }

    testImplementation(libs.junit)

    androidTestImplementation(platform(libs.compose.bom))
    androidTestImplementation(libs.compose.ui.test)
    androidTestImplementation(libs.test.runner)
    androidTestImplementation(libs.test.ext)
    androidTestImplementation(libs.work.testing)
    debugImplementation(libs.compose.ui.test.manifest)
}
