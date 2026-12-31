package app.life.panel.scan

import android.content.Context
import android.util.Size
import androidx.camera.compose.CameraXViewfinder
import androidx.camera.core.CameraSelector
import androidx.camera.core.ImageAnalysis
import androidx.camera.core.ImageProxy
import androidx.camera.core.InitializationException
import androidx.camera.core.Preview
import androidx.camera.core.SurfaceRequest
import androidx.camera.core.resolutionselector.ResolutionSelector
import androidx.camera.core.resolutionselector.ResolutionStrategy
import androidx.camera.lifecycle.ProcessCameraProvider
import androidx.camera.lifecycle.awaitInstance
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.lifecycle.LifecycleOwner
import androidx.lifecycle.compose.LocalLifecycleOwner
import java.util.concurrent.Executors
import kotlinx.coroutines.awaitCancellation
import kotlinx.coroutines.launch

private val SharpEnough = ResolutionSelector.Builder()
    .setResolutionStrategy(
        ResolutionStrategy(Size(1280, 720), ResolutionStrategy.FALLBACK_RULE_CLOSEST_HIGHER_THEN_LOWER),
    )
    .build()

private fun CodeReader.read(image: ImageProxy): String? = image.use {
    val brightness = it.planes[0]
    val bytes = ByteArray(brightness.buffer.remaining()).also(brightness.buffer::get)
    read(bytes, brightness.rowStride, it.width, it.height)
}

private fun ProcessCameraProvider.open(owner: LifecycleOwner, preview: Preview, analysis: ImageAnalysis): Boolean =
    try {
        val sides = listOf(CameraSelector.DEFAULT_BACK_CAMERA, CameraSelector.DEFAULT_FRONT_CAMERA)
        val side = sides.firstOrNull(::hasCamera)
        side?.let { bindToLifecycle(owner, it, preview, analysis) } != null
    } catch (_: IllegalArgumentException) {
        false
    } catch (_: IllegalStateException) {
        false
    }

private suspend fun camerasOf(context: Context): ProcessCameraProvider? = try {
    ProcessCameraProvider.awaitInstance(context)
} catch (_: InitializationException) {
    null
}

@Composable
fun CodeCamera(onText: (String) -> Unit, onNoCamera: () -> Unit, modifier: Modifier = Modifier) {
    val context = LocalContext.current
    val owner = LocalLifecycleOwner.current
    val tell by rememberUpdatedState(onText)
    val giveUp by rememberUpdatedState(onNoCamera)
    var request by remember { mutableStateOf<SurfaceRequest?>(null) }
    LaunchedEffect(owner) {
        val cameras = camerasOf(context) ?: return@LaunchedEffect giveUp()
        val eyes = Executors.newSingleThreadExecutor()
        val reader = CodeReader()
        val preview = Preview.Builder().build().apply { setSurfaceProvider { request = it } }
        val analysis = ImageAnalysis.Builder().setResolutionSelector(SharpEnough).build()
        analysis.setAnalyzer(eyes) { image -> reader.read(image)?.let { text -> launch { tell(text) } } }
        try {
            if (cameras.open(owner, preview, analysis)) awaitCancellation() else giveUp()
        } finally {
            cameras.unbind(preview, analysis)
            analysis.clearAnalyzer()
            eyes.shutdown()
        }
    }
    request?.let { CameraXViewfinder(it, modifier) }
}
