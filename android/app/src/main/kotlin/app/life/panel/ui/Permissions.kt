package app.life.panel.ui

import android.Manifest
import android.content.Context
import android.content.pm.PackageManager
import android.os.Build
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.ui.platform.LocalContext
import androidx.core.content.ContextCompat

fun Context.mayUse(permission: String): Boolean =
    ContextCompat.checkSelfPermission(this, permission) == PackageManager.PERMISSION_GRANTED

fun Context.mustAskAboutDevicesNearby(): Boolean =
    Build.VERSION.SDK_INT >= Build.VERSION_CODES.CINNAMON_BUN && !mayUse(Manifest.permission.ACCESS_LOCAL_NETWORK)

@Composable
fun rememberCameraQuestion(onAnswer: (Boolean) -> Unit): () -> Unit {
    val context = LocalContext.current
    return rememberQuestion(Manifest.permission.CAMERA, { !context.mayUse(it) }, onAnswer)
}

@Composable
fun rememberMicrophoneQuestion(onAnswer: (Boolean) -> Unit): () -> Unit {
    val context = LocalContext.current
    return rememberQuestion(Manifest.permission.RECORD_AUDIO, { !context.mayUse(it) }, onAnswer)
}

@Composable
fun rememberDevicesNearbyQuestion(onAnswer: (Boolean) -> Unit): () -> Unit {
    val context = LocalContext.current
    return rememberQuestion(LOCAL_NETWORK, { context.mustAskAboutDevicesNearby() }, onAnswer)
}

private const val LOCAL_NETWORK = "android.permission.ACCESS_LOCAL_NETWORK"

@Composable
private fun rememberQuestion(
    permission: String,
    mustAsk: (String) -> Boolean,
    onAnswer: (Boolean) -> Unit,
): () -> Unit {
    val answered by rememberUpdatedState(onAnswer)
    val ask = rememberLauncherForActivityResult(ActivityResultContracts.RequestPermission()) { answered(it) }
    return { if (mustAsk(permission)) ask.launch(permission) else answered(true) }
}
