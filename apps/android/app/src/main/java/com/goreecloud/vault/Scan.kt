// SPDX-License-Identifier: GPL-3.0-only
package com.goreecloud.vault

import android.annotation.SuppressLint
import android.content.ContentResolver
import android.content.Context
import android.graphics.Bitmap
import android.graphics.ImageDecoder
import android.graphics.ImageFormat.YUV_420_888
import android.graphics.Matrix
import android.graphics.RectF
import android.graphics.SurfaceTexture
import android.hardware.camera2.CameraAccessException
import android.hardware.camera2.CameraCaptureSession
import android.hardware.camera2.CameraCharacteristics
import android.hardware.camera2.CameraDevice
import android.hardware.camera2.CameraManager
import android.hardware.camera2.CaptureRequest
import android.hardware.camera2.params.OutputConfiguration
import android.hardware.camera2.params.SessionConfiguration
import android.media.Image
import android.media.ImageReader
import android.net.Uri
import android.os.Handler
import android.os.HandlerThread
import android.os.Looper
import android.util.Size
import android.view.Surface
import android.view.TextureView
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawing
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.layout.windowInsetsPadding
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.geometry.RoundRect
import androidx.compose.ui.graphics.ClipOp
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.drawscope.clipPath
import androidx.compose.ui.graphics.drawscope.rotate
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import androidx.compose.ui.viewinterop.AndroidView
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.LifecycleEventObserver
import java.util.concurrent.Executor
import kotlin.math.abs
import kotlin.math.max
import kotlin.math.min

private val BLACK = Color(0xFF0A0F20)

/** Enough for a code that fills a quarter of the picture, and little enough to look at many of them. */
private const val POINTS = 1280 * 960

/** Larger pictures are made smaller. Nothing that a person wants to scan gets lost by that. */
private val SIDES = listOf(2400, 1000)

@Composable
internal fun Scan(keeper: Keeper, window: MainActivity) {
    var broken by remember { mutableStateOf(false) }
    val eye = remember { Eye(window, keeper::readCode) { broken = true } }
    DisposableEffect(eye) {
        // Whoever goes elsewhere leaves no camera running behind them.
        val watch = LifecycleEventObserver { _, event ->
            if (event == Lifecycle.Event.ON_START) eye.open() else if (event == Lifecycle.Event.ON_STOP) eye.close()
        }
        window.lifecycle.addObserver(watch)
        onDispose {
            window.lifecycle.removeObserver(watch)
            eye.end()
        }
    }
    Box(Modifier.fillMaxSize().background(BLACK)) {
        AndroidView({ eye.view }, Modifier.fillMaxSize())
        Frame()
        Column(
            Modifier.fillMaxSize().windowInsetsPadding(WindowInsets.safeDrawing).padding(start = 8.dp, end = 20.dp, top = 8.dp, bottom = 20.dp),
            horizontalAlignment = Alignment.CenterHorizontally,
        ) {
            Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(6.dp), Alignment.CenterVertically) {
                Tool(LEFT, "Back", RING, keeper::codeBefore)
                Title("Scan the code", size = 25, color = RING)
            }
            Spacer(Modifier.weight(1f))
            Column(Modifier.padding(start = 12.dp).widthIn(max = 560.dp), Arrangement.spacedBy(6.dp), Alignment.CenterHorizontally) {
                Say(
                    if (broken) "The camera cannot be used right now" else "Hold the square code in the frame",
                    Modifier.semantics { liveRegion = LiveRegionMode.Polite }, 18, 650, RING, TextAlign.Center,
                )
                Say("Vault looks for the code on this phone and keeps no picture.", Modifier.padding(bottom = 14.dp), 15, color = PALE, align = TextAlign.Center)
                Box(
                    Modifier
                        .fillMaxWidth()
                        .heightIn(min = 56.dp)
                        .clip(RoundedCornerShape(18.dp))
                        .background(RING)
                        .clickable(role = Role.Button, onClick = window::choosePicture)
                        .padding(16.dp, 8.dp),
                    Alignment.Center,
                ) { Say("Choose a picture instead", size = 18, weight = 650, color = LIGHT.text, align = TextAlign.Center) }
            }
        }
    }
}

/** The frame is only a help for the hand: Vault looks at the whole picture. */
@Composable
private fun Frame() = Canvas(Modifier.fillMaxSize()) {
    val side = min(size.width * 0.74f, size.height * 0.42f)
    val hole = Rect(Offset((size.width - side) / 2, size.height * 0.28f), androidx.compose.ui.geometry.Size(side, side))
    val round = CornerRadius(24.dp.toPx())
    val inside = Path().apply { addRoundRect(RoundRect(hole, round)) }
    clipPath(inside, ClipOp.Difference) { drawRect(BLACK.copy(alpha = 0.62f)) }
    val arm = 48.dp.toPx()
    val corner = Path().apply {
        moveTo(hole.left, hole.top + arm)
        lineTo(hole.left, hole.top + round.y)
        quadraticTo(hole.left, hole.top, hole.left + round.x, hole.top)
        lineTo(hole.left + arm, hole.top)
    }
    for (turn in 0..3) rotate(90f * turn, hole.center) { drawPath(corner, GOLD, style = Stroke(6.dp.toPx(), cap = StrokeCap.Round)) }
}

/**
 * The camera, through Android itself. It looks until it finds one square code, says
 * once what is in it, and keeps no picture.
 */
private class Eye(private val app: Context, private val found: (String) -> Unit, private val broken: () -> Unit) {
    private val manager = app.getSystemService(CameraManager::class.java)
    private val main = Handler(Looper.getMainLooper())
    private val thread = HandlerThread("camera").apply { start() }
    private val behind = Handler(thread.looper)
    private val executor = Executor { behind.post(it) }

    // Only the thread of the camera uses these.
    private var camera: CameraDevice? = null
    private var reader: ImageReader? = null
    private var wanted = false

    @Volatile private var done = false

    /** How large the picture is that is on the screen, as the camera holds it. */
    private var shown = Size(1280, 960)

    val view = TextureView(app).apply {
        surfaceTextureListener = object : TextureView.SurfaceTextureListener {
            override fun onSurfaceTextureAvailable(surface: SurfaceTexture, width: Int, height: Int) = open()

            override fun onSurfaceTextureSizeChanged(surface: SurfaceTexture, width: Int, height: Int) = fit()

            override fun onSurfaceTextureUpdated(surface: SurfaceTexture) = Unit

            override fun onSurfaceTextureDestroyed(surface: SurfaceTexture): Boolean {
                close()
                return true
            }
        }
    }

    /** Fill the screen without making anything longer or wider than it is. */
    private fun fit() {
        val (wide, high) = view.width.toFloat() to view.height.toFloat()
        val turn = view.display?.rotation ?: Surface.ROTATION_0
        val middle = RectF(0f, 0f, wide, high).run { centerX() to centerY() }
        // The camera holds its picture lying, and the screen stands.
        val (a, b) = shown.height.toFloat() to shown.width.toFloat()
        view.setTransform(
            Matrix().apply {
                if (turn == Surface.ROTATION_90 || turn == Surface.ROTATION_270) {
                    val by = max(wide / b, high / a)
                    setScale(a * by / wide, b * by / high, middle.first, middle.second)
                    postRotate(if (turn == Surface.ROTATION_90) -90f else 90f, middle.first, middle.second)
                } else {
                    val by = max(wide / a, high / b)
                    setScale(a * by / wide, b * by / high, middle.first, middle.second)
                    if (turn == Surface.ROTATION_180) postRotate(180f, middle.first, middle.second)
                }
            },
        )
    }

    fun open() {
        val surface = view.surfaceTexture ?: return
        behind.post {
            if (wanted || done) return@post
            wanted = true
            try {
                start(surface)
            } catch (_: CameraAccessException) {
                failed()
            } catch (_: SecurityException) {
                failed() // the permission was taken away meanwhile
            } catch (_: IllegalArgumentException) {
                failed()
            }
        }
    }

    fun close() {
        behind.post(::stop)
    }

    fun end() {
        done = true
        behind.post(::stop)
        thread.quitSafely()
    }

    private fun failed() {
        stop()
        main.post(broken)
    }

    private fun stop() {
        wanted = false
        camera?.close()
        camera = null
        reader?.close()
        reader = null
    }

    @SuppressLint("MissingPermission") // asked for before this page opens
    private fun start(surface: SurfaceTexture) {
        fun facts(id: String) = manager.getCameraCharacteristics(id)
        val all = manager.cameraIdList
        val id = all.find { facts(it).get(CameraCharacteristics.LENS_FACING) == CameraCharacteristics.LENS_FACING_BACK } ?: all.firstOrNull() ?: return failed()
        val sizes = facts(id).get(CameraCharacteristics.SCALER_STREAM_CONFIGURATION_MAP) ?: return failed()
        val size = sizes.getOutputSizes(YUV_420_888).orEmpty().minByOrNull { abs(it.width * it.height - POINTS) } ?: return failed()
        val shape = size.width.toFloat() / size.height
        val screen = sizes.getOutputSizes(SurfaceTexture::class.java).orEmpty()
            .filter { abs(it.width.toFloat() / it.height - shape) < 0.02f && it.width <= 1920 }.maxByOrNull { it.width } ?: size
        surface.setDefaultBufferSize(screen.width, screen.height)
        main.post {
            shown = screen
            fit()
        }
        val focus = facts(id).get(CameraCharacteristics.CONTROL_AF_AVAILABLE_MODES)?.contains(CaptureRequest.CONTROL_AF_MODE_CONTINUOUS_PICTURE) == true
        val pictures = ImageReader.newInstance(size.width, size.height, YUV_420_888, 2)
        reader = pictures
        pictures.setOnImageAvailableListener({ it.acquireLatestImage()?.use(::look) }, behind)
        val outputs = listOf(Surface(surface), pictures.surface)
        manager.openCamera(
            id, executor,
            object : CameraDevice.StateCallback() {
                override fun onOpened(device: CameraDevice) {
                    if (!wanted) return device.close()
                    camera = device
                    try {
                        device.createCaptureSession(session(device, outputs, focus))
                    } catch (_: CameraAccessException) {
                        failed()
                    }
                }

                override fun onDisconnected(device: CameraDevice) = stop()

                override fun onError(device: CameraDevice, why: Int) {
                    device.close()
                    failed()
                }
            },
        )
    }

    private fun session(device: CameraDevice, outputs: List<Surface>, focus: Boolean) = SessionConfiguration(
        SessionConfiguration.SESSION_REGULAR, outputs.map(::OutputConfiguration), executor,
        object : CameraCaptureSession.StateCallback() {
            override fun onConfigured(session: CameraCaptureSession) {
                try {
                    val request = device.createCaptureRequest(CameraDevice.TEMPLATE_PREVIEW)
                    outputs.forEach(request::addTarget)
                    if (focus) request.set(CaptureRequest.CONTROL_AF_MODE, CaptureRequest.CONTROL_AF_MODE_CONTINUOUS_PICTURE)
                    session.setRepeatingRequest(request.build(), null, behind)
                } catch (_: CameraAccessException) {
                    failed()
                } catch (_: IllegalStateException) {
                    // It was closed meanwhile.
                }
            }

            override fun onConfigureFailed(session: CameraCaptureSession) = failed()
        },
    )

    /** The first plane is how light each point is. That is all a square code needs. */
    private fun look(picture: Image) {
        if (done) return
        val (plane, wide, high) = Triple(picture.planes[0], picture.width, picture.height)
        val grey = ByteArray(wide * high)
        for (y in 0 until high) {
            plane.buffer.position(y * plane.rowStride)
            plane.buffer.get(grey, y * wide, wide)
        }
        val text = String(Bridge.find(wide, grey))
        grey.fill(0)
        if (text.isEmpty()) return
        done = true
        stop()
        main.post { found(text) }
    }
}

/** What the square code in a picture says. Vault sees only the picture that somebody chose. */
internal fun codeIn(files: ContentResolver, source: Uri): String {
    for (side in SIDES) {
        val picture = ImageDecoder.decodeBitmap(ImageDecoder.createSource(files, source)) { decoder, info, _ ->
            decoder.allocator = ImageDecoder.ALLOCATOR_SOFTWARE
            val by = side.toFloat() / max(info.size.width, info.size.height)
            if (by < 1) decoder.setTargetSize(max(1, (info.size.width * by).toInt()), max(1, (info.size.height * by).toInt()))
        }
        val text = String(Bridge.find(picture.width, grey(picture)))
        picture.recycle()
        if (text.isNotEmpty()) return text
    }
    return ""
}

private fun grey(picture: Bitmap): ByteArray {
    val points = IntArray(picture.width * picture.height)
    picture.getPixels(points, 0, picture.width, 0, 0, picture.width, picture.height)
    return ByteArray(points.size) {
        val point = points[it]
        val (red, green, blue) = Triple(point shr 16 and 0xff, point shr 8 and 0xff, point and 0xff)
        // Behind a picture that one can look through, there is a white page.
        val solid = point ushr 24
        val light = (red * 299 + green * 587 + blue * 114) / 1_000
        ((light * solid + 255 * (255 - solid)) / 255).toByte()
    }
}
