import java.io.File
import javax.inject.Inject
import org.gradle.api.DefaultTask
import org.gradle.api.file.ConfigurableFileCollection
import org.gradle.api.file.DirectoryProperty
import org.gradle.api.provider.ListProperty
import org.gradle.api.provider.Property
import org.gradle.api.tasks.Input
import org.gradle.api.tasks.InputFiles
import org.gradle.api.tasks.Internal
import org.gradle.api.tasks.OutputDirectory
import org.gradle.api.tasks.PathSensitive
import org.gradle.api.tasks.PathSensitivity
import org.gradle.api.tasks.TaskAction
import org.gradle.process.ExecOperations

const val RUST_LIBRARY = "liblife_mobile.so"
private const val HIDDEN_HOME = "/home"

enum class Abi(val folder: String, val rustTarget: String) {
    ARM64("arm64-v8a", "aarch64-linux-android"),
    X86_64("x86_64", "x86_64-linux-android"),
}

abstract class BuildRustLibrary @Inject constructor(private val processes: ExecOperations) : DefaultTask() {
    @get:InputFiles
    @get:PathSensitive(PathSensitivity.RELATIVE)
    abstract val sources: ConfigurableFileCollection

    @get:Internal
    abstract val workspace: DirectoryProperty

    @get:Internal
    abstract val cargoOutput: DirectoryProperty

    @get:Internal
    abstract val ndk: DirectoryProperty

    @get:Input
    abstract val ndkVersion: Property<String>

    @get:Input
    abstract val optimisesWholeProgram: Property<Boolean>

    @get:Input
    abstract val minSdk: Property<Int>

    @get:Input
    abstract val abis: ListProperty<Abi>

    @get:OutputDirectory
    abstract val libraries: DirectoryProperty

    @TaskAction
    fun build() {
        val output = libraries.get().asFile
        output.deleteRecursively()
        abis.get().forEach { abi ->
            compile(abi)
            val built = cargoOutput.file("${abi.rustTarget}/release/$RUST_LIBRARY").get().asFile
            built.copyTo(File(output, "${abi.folder}/$RUST_LIBRARY"))
        }
    }

    private fun compile(abi: Abi) {
        val clang = ndk.file(
            "toolchains/llvm/prebuilt/linux-x86_64/bin/${abi.rustTarget}${minSdk.get()}-clang",
        ).get().asFile
        val variables = "CARGO_TARGET_${abi.rustTarget.uppercase().replace('-', '_')}"
        val home = System.getProperty("user.home")
        processes.exec {
            workingDir(workspace)
            environment("CARGO_TARGET_DIR", cargoOutput.get().asFile.path)
            environment("CC_${abi.rustTarget.replace('-', '_')}", clang.path)
            environment("AR_${abi.rustTarget.replace('-', '_')}", File(clang.parentFile, "llvm-ar").path)
            environment("CARGO_PROFILE_RELEASE_STRIP", "none")
            if (optimisesWholeProgram.get()) {
                environment("CARGO_PROFILE_RELEASE_LTO", "fat")
                environment("CARGO_PROFILE_RELEASE_CODEGEN_UNITS", "1")
            }
            environment("${variables}_LINKER", clang.path)
            environment("${variables}_RUSTFLAGS", "--remap-path-prefix=$home=$HIDDEN_HOME")
            commandLine(
                "cargo", "build", "--locked", "--release", "--package", "life-mobile",
                "--target", abi.rustTarget,
            )
        }
    }
}
