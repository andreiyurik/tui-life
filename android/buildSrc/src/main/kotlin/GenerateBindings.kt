import javax.inject.Inject
import org.gradle.api.DefaultTask
import org.gradle.api.file.DirectoryProperty
import org.gradle.api.tasks.InputDirectory
import org.gradle.api.tasks.Internal
import org.gradle.api.tasks.OutputDirectory
import org.gradle.api.tasks.PathSensitive
import org.gradle.api.tasks.PathSensitivity
import org.gradle.api.tasks.TaskAction
import org.gradle.process.ExecOperations

abstract class GenerateBindings @Inject constructor(private val processes: ExecOperations) : DefaultTask() {
    @get:InputDirectory
    @get:PathSensitive(PathSensitivity.RELATIVE)
    abstract val libraries: DirectoryProperty

    @get:Internal
    abstract val workspace: DirectoryProperty

    @get:Internal
    abstract val cargoOutput: DirectoryProperty

    @get:OutputDirectory
    abstract val kotlin: DirectoryProperty

    @TaskAction
    fun generate() {
        val library = libraries.get().asFile.walk().first { it.name == RUST_LIBRARY }
        processes.exec {
            workingDir(workspace)
            environment("CARGO_TARGET_DIR", cargoOutput.get().asFile.path)
            commandLine(
                "cargo", "run", "--locked", "--quiet", "--package", "life-mobile", "--features", "bindgen",
                "--bin", "uniffi-bindgen", "--", "generate", library.path,
                "--language", "kotlin", "--no-format", "--out-dir", kotlin.get().asFile.path,
            )
        }
    }
}
