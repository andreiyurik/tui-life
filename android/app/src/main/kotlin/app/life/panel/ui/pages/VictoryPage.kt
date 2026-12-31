package app.life.panel.ui.pages

import androidx.activity.compose.BackHandler
import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.LinearEasing
import androidx.compose.animation.core.tween
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.unit.dp
import app.life.core.GoalsPage
import app.life.core.Peak
import app.life.panel.ui.LifeActions
import app.life.panel.ui.Stop
import app.life.panel.ui.draw.VICTORY_IS_TOLD
import app.life.panel.ui.draw.VICTORY_LASTS
import app.life.panel.ui.draw.VictoryScene
import app.life.panel.ui.parts.SceneAboveWords
import app.life.panel.ui.parts.ToTheMountains
import app.life.panel.ui.theme.LifeTheme
import app.life.panel.ui.theme.Space
import app.life.panel.ui.theme.Type

private const val MILLIS = 1000
private const val WORDS_APPEAR = 0.3f
private val TallScene = 560.dp

@Composable
fun ColumnScope.VictoryPage(goals: GoalsPage, stop: Stop.Victory, actions: LifeActions) {
    val route = actions.route
    val peak = goals.peaks.find { it.reference == stop.reference }
    if (peak == null) {
        LaunchedEffect(Unit) { if (route.stop == stop) route.toGoals() }
        return
    }
    BackHandler { actions.back { route.toGoals() } }
    var isOver by rememberSaveable { mutableStateOf(false) }
    val time = remember { Animatable(if (isOver) VICTORY_LASTS else 0f) }
    LaunchedEffect(Unit) {
        time.animateTo(VICTORY_LASTS, tween((VICTORY_LASTS * MILLIS).toInt(), easing = LinearEasing))
        isOver = true
    }
    BoxWithConstraints(Modifier.weight(1f).fillMaxWidth()) {
        SceneAboveWords(
            maxHeight,
            Modifier.fillMaxSize().verticalScroll(rememberScrollState()),
            most = TallScene,
            scene = { VictoryScene(peak, goals.haveNorthernLights, time::value, Modifier.fillMaxSize()) },
        ) {
            WordsOfTheDay(peak, time::value)
        }
    }
    ToTheMountains(stop.change, actions, onUndone = { route.toGoals(Stop.Goal(stop.reference)) })
}

@Composable
private fun WordsOfTheDay(peak: Peak, time: () -> Float) {
    val palette = LifeTheme.palette
    fun appearing(place: Int) = Modifier.graphicsLayer {
        alpha = ((time() - VICTORY_IS_TOLD) / WORDS_APPEAR - place).coerceIn(0f, 1f)
    }
    Column(Modifier.padding(Space.side), verticalArrangement = Arrangement.spacedBy(Space.tight)) {
        Text(peak.title, style = Type.large, color = palette.bright)
        peak.why?.let { Text("\u201C$it\u201D", appearing(0), style = Type.quote, color = palette.text) }
        Text(peak.`when`, appearing(1), style = Type.body, color = palette.text)
        if (peak.sums.isNotEmpty()) Text(peak.sums, appearing(2), style = Type.body, color = palette.muted)
    }
}
