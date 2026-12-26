#!/usr/bin/env python3
"""Patch generated Tauri Android project (`src-tauri/gen/android`) with:
- Full companion permissions + usesCleartextTraffic + allowBackup=false
- `window.AsunaNative` (@JavascriptInterface) for real Android SpeechRecognizer,
  TextToSpeech, runtime permission requests, and special-access status checks
- Preserves Tauri's `RustWebChromeClient` completely (fixes file chooser / console!)
- Registers Asuna in Default Assistant, Accessibility, and Notification Access menus
"""
from pathlib import Path

ROOT = Path("src-tauri/gen/android/app/src/main")
MANIFEST = ROOT / "AndroidManifest.xml"
RES_XML = ROOT / "res" / "xml"
JAVA_ROOT = ROOT / "java" / "com" / "meuxe" / "app"

PERMISSIONS = [
    "android.permission.RECORD_AUDIO",
    "android.permission.CAMERA",
    "android.permission.READ_CONTACTS",
    "android.permission.READ_CALENDAR",
    "android.permission.CALL_PHONE",
    "android.permission.POST_NOTIFICATIONS",
    "android.permission.READ_MEDIA_IMAGES",
    "android.permission.READ_MEDIA_VIDEO",
    "android.permission.BLUETOOTH_CONNECT",
    "android.permission.RECEIVE_BOOT_COMPLETED",
    "android.permission.WAKE_LOCK",
    "android.permission.SYSTEM_ALERT_WINDOW",
    "android.permission.FOREGROUND_SERVICE",
    "android.permission.FOREGROUND_SERVICE_MICROPHONE",
    "android.permission.FOREGROUND_SERVICE_SPECIAL_USE",
    "android.permission.WRITE_SETTINGS",
    "android.permission.ACCESS_NOTIFICATION_POLICY",
    "android.permission.SCHEDULE_EXACT_ALARM",
    "com.android.alarm.permission.SET_ALARM",
    "android.permission.REQUEST_IGNORE_BATTERY_OPTIMIZATIONS",
]

QUERIES_XML = """    <queries>
        <intent>
            <action android:name="android.intent.action.MAIN" />
            <category android:name="android.intent.category.LAUNCHER" />
        </intent>
        <intent>
            <action android:name="android.speech.RecognitionService" />
        </intent>
        <intent>
            <action android:name="android.speech.action.RECOGNIZE_SPEECH" />
        </intent>
        <intent>
            <action android:name="android.intent.action.TTS_SERVICE" />
        </intent>
    </queries>
"""

SERVICE_XML = """        <!-- Default Digital Assistant (VoiceInteractionService) -->
        <service
            android:name=".AsunaVoiceInteractionService"
            android:exported="true"
            android:label="@string/app_name"
            android:permission="android.permission.BIND_VOICE_INTERACTION">
            <meta-data
                android:name="android.voice_interaction"
                android:resource="@xml/voice_interaction_service" />
            <intent-filter>
                <action android:name="android.service.voice.VoiceInteractionService" />
            </intent-filter>
        </service>

        <service
            android:name=".AsunaVoiceInteractionSessionService"
            android:exported="true"
            android:permission="android.permission.BIND_VOICE_INTERACTION" />

        <service
            android:name=".AsunaRecognitionService"
            android:exported="true"
            android:label="@string/app_name">
            <intent-filter>
                <action android:name="android.speech.RecognitionService" />
                <category android:name="android.intent.category.DEFAULT" />
            </intent-filter>
        </service>

        <!-- Accessibility Service (non-root screen control) -->
        <service
            android:name=".AsunaAccessibilityService"
            android:exported="true"
            android:label="@string/app_name"
            android:permission="android.permission.BIND_ACCESSIBILITY_SERVICE">
            <intent-filter>
                <action android:name="android.accessibilityservice.AccessibilityService" />
            </intent-filter>
            <meta-data
                android:name="android.accessibilityservice"
                android:resource="@xml/accessibility_config" />
        </service>

        <!-- Notification Listener (read alerts aloud & media control) -->
        <service
            android:name=".AsunaNotificationService"
            android:exported="true"
            android:label="@string/app_name"
            android:permission="android.permission.BIND_NOTIFICATION_LISTENER_SERVICE">
            <intent-filter>
                <action android:name="android.service.notification.NotificationListenerService" />
            </intent-filter>
        </service>

        <!-- Quick Settings Tile -->
        <service
            android:name=".AsunaTileService"
            android:exported="true"
            android:icon="@android:drawable/ic_btn_speak_now"
            android:label="@string/app_name"
            android:permission="android.permission.BIND_QUICK_SETTINGS_TILE">
            <intent-filter>
                <action android:name="android.service.quicksettings.action.QS_TILE" />
            </intent-filter>
        </service>

        <!-- Boot Receiver -->
        <receiver
            android:name=".AsunaBootReceiver"
            android:exported="true">
            <intent-filter>
                <action android:name="android.intent.action.BOOT_COMPLETED" />
            </intent-filter>
        </receiver>

        <!-- Share Sheet Receiver (text, image, video) -->
        <activity
            android:name=".AsunaShareActivity"
            android:exported="true"
            android:excludeFromRecents="true"
            android:noHistory="true"
            android:theme="@android:style/Theme.Translucent.NoTitleBar">
            <intent-filter>
                <action android:name="android.intent.action.SEND" />
                <category android:name="android.intent.category.DEFAULT" />
                <data android:mimeType="text/plain" />
            </intent-filter>
            <intent-filter>
                <action android:name="android.intent.action.SEND" />
                <category android:name="android.intent.category.DEFAULT" />
                <data android:mimeType="image/*" />
            </intent-filter>
            <intent-filter>
                <action android:name="android.intent.action.SEND" />
                <category android:name="android.intent.category.DEFAULT" />
                <data android:mimeType="video/*" />
            </intent-filter>
        </activity>
"""

VOICE_INTERACTION_XML = """<?xml version="1.0" encoding="utf-8"?>
<voice-interaction-service
    xmlns:android="http://schemas.android.com/apk/res/android"
    android:sessionService="com.meuxe.app.AsunaVoiceInteractionSessionService"
    android:recognitionService="com.meuxe.app.AsunaRecognitionService"
    android:supportsAssist="true"
    android:supportsLaunchVoiceAssistFromKeyguard="true"
    android:supportsLocalInteraction="true" />
"""

ACCESSIBILITY_XML = """<?xml version="1.0" encoding="utf-8"?>
<accessibility-service
    xmlns:android="http://schemas.android.com/apk/res/android"
    android:accessibilityEventTypes="typeWindowStateChanged|typeWindowContentChanged"
    android:accessibilityFeedbackType="feedbackGeneric"
    android:accessibilityFlags="flagDefault|flagRetrieveInteractiveWindows|flagReportViewIds"
    android:canPerformGestures="true"
    android:canRetrieveWindowContent="true"
    android:canTakeScreenshot="true"
    android:description="@string/asuna_a11y_desc"
    android:notificationTimeout="100" />
"""

ASUNA_SERVICES_KT = """package com.meuxe.app

import android.accessibilityservice.AccessibilityService
import android.app.Activity
import android.app.Notification
import android.app.RemoteInput
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.os.Bundle
import android.service.notification.NotificationListenerService
import android.service.notification.StatusBarNotification
import android.service.quicksettings.TileService
import android.service.voice.VoiceInteractionService
import android.service.voice.VoiceInteractionSession
import android.service.voice.VoiceInteractionSessionService
import android.speech.RecognitionService
import android.view.View
import android.view.accessibility.AccessibilityEvent
import android.view.accessibility.AccessibilityNodeInfo

private val PRIVACY_BLOCK_FRAGMENTS = listOf(
    "bank", "upi", "paytm", "phonepe", "gpay", "tez", "bhim", "paypal",
    "bitwarden", "1password", "keepass", "lastpass", "dashlane",
    "authenticator", "authy", "com.android.settings.password",
)

private fun isPrivacyBlocked(pkg: String): Boolean {
    val l = pkg.lowercase()
    return PRIVACY_BLOCK_FRAGMENTS.any { l.contains(it) }
}

class AsunaVoiceInteractionService : VoiceInteractionService()

class AsunaVoiceInteractionSessionService : VoiceInteractionSessionService() {
    override fun onNewSession(args: Bundle?): VoiceInteractionSession =
        AsunaVoiceInteractionSession(this)
}

class AsunaVoiceInteractionSession(context: Context) : VoiceInteractionSession(context) {
    private var barViews: List<View> = emptyList()
    private var statusText: android.widget.TextView? = null
    private var animHandler: android.os.Handler? = null
    private var recognizer: android.speech.SpeechRecognizer? = null
    private var amp = 0.25f

    private val animRunnable = object : Runnable {
        override fun run() {
            val t = System.currentTimeMillis() / 160.0
            barViews.forEachIndexed { idx, v ->
                val wave = 0.35 + 0.65 * kotlin.math.abs(kotlin.math.sin(t + idx * 0.55))
                val hDp = (8 + (24 * wave * (0.45 + 0.55 * amp))).toInt()
                val lp = v.layoutParams
                lp.height = (hDp * context.resources.displayMetrics.density).toInt()
                v.layoutParams = lp
            }
            animHandler?.postDelayed(this, 65L)
        }
    }

    override fun onCreateContentView(): View {
        val d = context.resources.displayMetrics.density
        val root = android.widget.FrameLayout(context).apply {
            setPadding((16 * d).toInt(), 0, (16 * d).toInt(), (28 * d).toInt())
        }
        val wrap = android.widget.LinearLayout(context).apply {
            orientation = android.widget.LinearLayout.VERTICAL
            gravity = android.view.Gravity.CENTER_HORIZONTAL
        }

        // Top subtle status pill
        val label = android.widget.TextView(context).apply {
            text = "Listening..."
            textSize = 13f
            setTextColor(android.graphics.Color.parseColor("#2B211E"))
            setPadding((16 * d).toInt(), (8 * d).toInt(), (16 * d).toInt(), (8 * d).toInt())
            background = android.graphics.drawable.GradientDrawable().apply {
                setColor(android.graphics.Color.parseColor("#F5FFFFFF"))
                cornerRadius = 999f * d
                setStroke((1 * d).toInt(), android.graphics.Color.parseColor("#22F4A4C2"))
            }
        }
        statusText = label
        val lpLabel = android.widget.LinearLayout.LayoutParams(
            android.view.ViewGroup.LayoutParams.WRAP_CONTENT,
            android.view.ViewGroup.LayoutParams.WRAP_CONTENT,
        ).apply { bottomMargin = (10 * d).toInt() }
        wrap.addView(label, lpLabel)

        // Exact Gemini-style glowing blush pill
        val pill = android.widget.LinearLayout(context).apply {
            orientation = android.widget.LinearLayout.HORIZONTAL
            gravity = android.view.Gravity.CENTER_VERTICAL
            setPadding((12 * d).toInt(), (10 * d).toInt(), (12 * d).toInt(), (10 * d).toInt())
            elevation = 16f * d
            background = android.graphics.drawable.GradientDrawable(
                android.graphics.drawable.GradientDrawable.Orientation.BL_TR,
                intArrayOf(
                    android.graphics.Color.parseColor("#FFFCE8EF"),
                    android.graphics.Color.parseColor("#FFFFFFFF"),
                    android.graphics.Color.parseColor("#FFFBE4EC"),
                ),
            ).apply {
                cornerRadius = 999f * d
                setStroke((1.5f * d).toInt(), android.graphics.Color.parseColor("#55F48FB1"))
            }
        }

        // Left + button (opens full Asuna app)
        val plusBtn = android.widget.TextView(context).apply {
            text = "+"
            textSize = 24f
            gravity = android.view.Gravity.CENTER
            setTextColor(android.graphics.Color.parseColor("#4A3C38"))
            layoutParams = android.widget.LinearLayout.LayoutParams((42 * d).toInt(), (42 * d).toInt())
            setOnClickListener { openFullApp() }
        }
        pill.addView(plusBtn)

        // Center animated waveform bars
        val waveRow = android.widget.LinearLayout(context).apply {
            orientation = android.widget.LinearLayout.HORIZONTAL
            gravity = android.view.Gravity.CENTER
            layoutParams = android.widget.LinearLayout.LayoutParams(0, (36 * d).toInt(), 1f)
        }
        val bars = (0 until 11).map {
            View(context).apply {
                background = android.graphics.drawable.GradientDrawable().apply {
                    setColor(android.graphics.Color.parseColor("#2B211E"))
                    cornerRadius = 999f * d
                }
                layoutParams = android.widget.LinearLayout.LayoutParams(
                    (3 * d).toInt(),
                    (12 * d).toInt(),
                ).apply {
                    marginStart = (3 * d).toInt()
                    marginEnd = (3 * d).toInt()
                }
            }.also { waveRow.addView(it) }
        }
        barViews = bars
        pill.addView(waveRow)

        // Right glowing pink mic button
        val micBtn = android.widget.TextView(context).apply {
            text = "●"
            textSize = 18f
            gravity = android.view.Gravity.CENTER
            setTextColor(android.graphics.Color.parseColor("#9D174D"))
            layoutParams = android.widget.LinearLayout.LayoutParams((44 * d).toInt(), (44 * d).toInt())
            background = android.graphics.drawable.GradientDrawable().apply {
                shape = android.graphics.drawable.GradientDrawable.OVAL
                setColor(android.graphics.Color.parseColor("#FFF8C4D4"))
            }
            setOnClickListener { startOverlayListen() }
        }
        pill.addView(micBtn)

        val pillLp = android.widget.LinearLayout.LayoutParams(
            android.view.ViewGroup.LayoutParams.MATCH_PARENT,
            android.view.ViewGroup.LayoutParams.WRAP_CONTENT,
        )
        wrap.addView(pill, pillLp)

        val wrapLp = android.widget.FrameLayout.LayoutParams(
            android.view.ViewGroup.LayoutParams.MATCH_PARENT,
            android.view.ViewGroup.LayoutParams.WRAP_CONTENT,
            android.view.Gravity.BOTTOM,
        )
        root.addView(wrap, wrapLp)
        return root
    }

    override fun onShow(args: Bundle?, showFlags: Int) {
        super.onShow(args, showFlags)
        animHandler = android.os.Handler(android.os.Looper.getMainLooper())
        animHandler?.post(animRunnable)
        startOverlayListen()
    }

    override fun onHide() {
        animHandler?.removeCallbacks(animRunnable)
        runCatching { recognizer?.destroy() }
        recognizer = null
        super.onHide()
    }

    private fun handleOverlayCommand(raw: String) {
        val lower = raw.lowercase()
        val am = context.getSystemService(Context.AUDIO_SERVICE) as android.media.AudioManager
        fun sendKey(code: Int) {
            am.dispatchMediaKeyEvent(android.view.KeyEvent(android.view.KeyEvent.ACTION_DOWN, code))
            am.dispatchMediaKeyEvent(android.view.KeyEvent(android.view.KeyEvent.ACTION_UP, code))
        }
        when {
            lower.contains("next") || lower.contains("skip") || lower.contains("change track") || lower.contains("change song") -> {
                sendKey(android.view.KeyEvent.KEYCODE_MEDIA_NEXT)
                statusText?.text = "Skipped track"
            }
            lower.contains("prev") || lower.contains("last song") || lower.contains("previous") -> {
                sendKey(android.view.KeyEvent.KEYCODE_MEDIA_PREVIOUS)
                statusText?.text = "Previous track"
            }
            lower.contains("pause") || lower.contains("stop music") -> {
                sendKey(android.view.KeyEvent.KEYCODE_MEDIA_PAUSE)
                statusText?.text = "Paused"
            }
            lower == "play" || lower.contains("resume") -> {
                sendKey(android.view.KeyEvent.KEYCODE_MEDIA_PLAY)
                statusText?.text = "Playing"
            }
            lower.startsWith("play ") -> {
                val q = raw.substring(5).trim()
                val i = Intent(android.provider.MediaStore.INTENT_ACTION_MEDIA_PLAY_FROM_SEARCH).apply {
                    putExtra(android.app.SearchManager.QUERY, q)
                    addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
                }
                runCatching { context.startActivity(i) }
                statusText?.text = "Playing $q"
            }
            lower.startsWith("open ") -> {
                val app = lower.removePrefix("open ").trim()
                val pkg = when (app) {
                    "youtube", "yt" -> "com.google.android.youtube"
                    "spotify" -> "com.spotify.music"
                    "chrome" -> "com.android.chrome"
                    "instagram", "ig" -> "com.instagram.android"
                    "whatsapp" -> "com.whatsapp"
                    "settings" -> "com.android.settings"
                    else -> null
                }
                val launch = pkg?.let { context.packageManager.getLaunchIntentForPackage(it) }
                if (launch != null) {
                    launch.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
                    context.startActivity(launch)
                    statusText?.text = "Opened $app"
                } else {
                    statusText?.text = "Heard: $raw"
                }
            }
            else -> {
                statusText?.text = "Heard: $raw"
            }
        }
    }

    private fun openFullApp() {
        val launch = Intent(context, MainActivity::class.java).apply {
            addFlags(Intent.FLAG_ACTIVITY_NEW_TASK or Intent.FLAG_ACTIVITY_SINGLE_TOP)
        }
        context.startActivity(launch)
        hide()
    }

    private fun findExternalRec(): android.content.ComponentName? {
        val intent = Intent("android.speech.RecognitionService")
        val services = context.packageManager.queryIntentServices(intent, android.content.pm.PackageManager.GET_META_DATA)
        val pick = services.firstOrNull {
            it.serviceInfo.packageName != context.packageName &&
                it.serviceInfo.packageName.contains("google", ignoreCase = true)
        } ?: services.firstOrNull { it.serviceInfo.packageName != context.packageName }
        return pick?.serviceInfo?.let { android.content.ComponentName(it.packageName, it.name) }
    }

    private fun startOverlayListen() {
        statusText?.text = "Listening..."
        val provider = findExternalRec() ?: run {
            statusText?.text = "Tap + to open Asuna"
            return
        }
        runCatching { recognizer?.destroy() }
        animHandler?.postDelayed({
            recognizer = android.speech.SpeechRecognizer.createSpeechRecognizer(context, provider).apply {
                setRecognitionListener(object : android.speech.RecognitionListener {
                    override fun onReadyForSpeech(params: Bundle?) { statusText?.text = "Listening..." }
                    override fun onBeginningOfSpeech() {}
                    override fun onRmsChanged(rmsdB: Float) {
                        amp = ((rmsdB + 2f) / 10f).coerceIn(0.15f, 1.0f)
                    }
                    override fun onBufferReceived(buffer: ByteArray?) {}
                    override fun onEndOfSpeech() { amp = 0.2f }
                    override fun onError(error: Int) {
                        statusText?.text = "Tap pink button to retry"
                    }
                    override fun onResults(results: Bundle?) {
                        val txt = results?.getStringArrayList(android.speech.SpeechRecognizer.RESULTS_RECOGNITION)?.firstOrNull().orEmpty().trim()
                        if (txt.isNotEmpty()) {
                            statusText?.text = txt
                            // Stay right in the overlay (never force-open full app unless user taps +)
                            handleOverlayCommand(txt)
                        } else {
                            statusText?.text = "Didn't catch that"
                        }
                    }
                    override fun onPartialResults(partialResults: Bundle?) {
                        val txt = partialResults?.getStringArrayList(android.speech.SpeechRecognizer.RESULTS_RECOGNITION)?.firstOrNull().orEmpty().trim()
                        if (txt.isNotEmpty()) statusText?.text = txt
                    }
                    override fun onEvent(eventType: Int, params: Bundle?) {}
                })
            }
            val i = Intent(android.speech.RecognizerIntent.ACTION_RECOGNIZE_SPEECH).apply {
                putExtra(android.speech.RecognizerIntent.EXTRA_LANGUAGE_MODEL, android.speech.RecognizerIntent.LANGUAGE_MODEL_FREE_FORM)
                putExtra(android.speech.RecognizerIntent.EXTRA_LANGUAGE, "en-US")
                putExtra(android.speech.RecognizerIntent.EXTRA_PARTIAL_RESULTS, true)
                putExtra(android.speech.RecognizerIntent.EXTRA_MAX_RESULTS, 1)
            }
            recognizer?.startListening(i)
        }, 120L)
    }
}

class AsunaRecognitionService : RecognitionService() {
    override fun onStartListening(recognizerIntent: Intent?, listener: Callback?) {}
    override fun onCancel(listener: Callback?) {}
    override fun onStopListening(listener: Callback?) {}
}

class AsunaAccessibilityService : AccessibilityService() {
    override fun onServiceConnected() {
        super.onServiceConnected()
        instance = this
    }
    override fun onAccessibilityEvent(event: AccessibilityEvent?) {}
    override fun onInterrupt() {}
    override fun onDestroy() {
        if (instance === this) instance = null
        super.onDestroy()
    }

    fun clickByText(query: String): Boolean {
        val root = rootInActiveWindow ?: return false
        if (isPrivacyBlocked(root.packageName?.toString().orEmpty())) return false
        val node = findNode(root) { !it.isPassword && (it.text?.toString()?.contains(query, true) == true || it.contentDescription?.toString()?.contains(query, true) == true) } ?: return false
        var cur: AccessibilityNodeInfo? = node
        while (cur != null) {
            if (cur.isClickable) return cur.performAction(AccessibilityNodeInfo.ACTION_CLICK)
            cur = cur.parent
        }
        return false
    }

    fun typeUnicode(text: String): Boolean {
        val root = rootInActiveWindow ?: return false
        if (isPrivacyBlocked(root.packageName?.toString().orEmpty())) return false
        val node = findNode(root) { it.isEditable && !it.isPassword } ?: return false
        val args = Bundle().apply { putCharSequence(AccessibilityNodeInfo.ACTION_ARGUMENT_SET_TEXT_CHARSEQUENCE, text) }
        return node.performAction(AccessibilityNodeInfo.ACTION_SET_TEXT, args)
    }

    fun scroll(dir: String): Boolean {
        val root = rootInActiveWindow ?: return false
        if (isPrivacyBlocked(root.packageName?.toString().orEmpty())) return false
        val node = findNode(root) { it.isScrollable } ?: return false
        val action = if (dir.equals("up", true)) AccessibilityNodeInfo.ACTION_SCROLL_BACKWARD else AccessibilityNodeInfo.ACTION_SCROLL_FORWARD
        return node.performAction(action)
    }

    private fun findNode(root: AccessibilityNodeInfo, pred: (AccessibilityNodeInfo) -> Boolean): AccessibilityNodeInfo? {
        if (pred(root)) return root
        for (i in 0 until root.childCount) {
            val child = root.getChild(i) ?: continue
            val hit = findNode(child, pred)
            if (hit != null) return hit
        }
        return null
    }

    companion object {
        @Volatile
        var instance: AsunaAccessibilityService? = null
    }
}

class AsunaNotificationService : NotificationListenerService() {
    override fun onListenerConnected() {
        super.onListenerConnected()
        instance = this
    }
    override fun onNotificationPosted(sbn: StatusBarNotification?) {
        if (sbn == null || isPrivacyBlocked(sbn.packageName.orEmpty())) return
        val extras = sbn.notification.extras
        val title = extras.getCharSequence(Notification.EXTRA_TITLE)?.toString().orEmpty()
        val text = extras.getCharSequence(Notification.EXTRA_TEXT)?.toString().orEmpty()
        if (text.isNotBlank()) {
            latestAlerts[sbn.key] = Triple(sbn.packageName.orEmpty(), title, text)
        }
    }
    override fun onNotificationRemoved(sbn: StatusBarNotification?) {
        if (sbn != null) latestAlerts.remove(sbn.key)
    }
    override fun onListenerDisconnected() {
        if (instance === this) instance = null
        super.onListenerDisconnected()
    }
    companion object {
        @Volatile
        var instance: AsunaNotificationService? = null
        val latestAlerts = java.util.concurrent.ConcurrentHashMap<String, Triple<String, String, String>>()
    }
}

class AsunaTileService : TileService() {
    override fun onClick() {
        super.onClick()
        val intent = Intent(this, MainActivity::class.java).apply {
            addFlags(Intent.FLAG_ACTIVITY_NEW_TASK or Intent.FLAG_ACTIVITY_SINGLE_TOP)
        }
        startActivity(intent)
    }
}

class AsunaBootReceiver : BroadcastReceiver() {
    override fun onReceive(context: Context, intent: Intent) {
        // Ready hook for future scheduled routines & wake service auto-start
    }
}

class AsunaShareActivity : Activity() {
    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        val launch = Intent(this, MainActivity::class.java).apply {
            addFlags(Intent.FLAG_ACTIVITY_NEW_TASK or Intent.FLAG_ACTIVITY_SINGLE_TOP)
        }
        startActivity(launch)
        finish()
    }
}
"""

ASUNA_NATIVE_BRIDGE_KT = """package com.meuxe.app

import android.Manifest
import android.app.Activity
import android.app.NotificationManager
import android.app.role.RoleManager
import android.content.ComponentName
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.net.Uri
import android.os.Build
import android.os.Bundle
import android.os.Handler
import android.os.Looper
import android.os.PowerManager
import android.provider.Settings
import android.speech.RecognitionListener
import android.speech.RecognizerIntent
import android.speech.SpeechRecognizer
import android.speech.tts.TextToSpeech
import android.speech.tts.UtteranceProgressListener
import android.webkit.JavascriptInterface
import android.webkit.WebView
import androidx.core.app.ActivityCompat
import androidx.core.content.ContextCompat
import org.json.JSONObject
import java.util.Locale
import java.util.UUID

class AsunaNativeBridge(
    private val activity: Activity,
    private val webView: WebView,
) {
    private val mainHandler = Handler(Looper.getMainLooper())
    private var recognizer: SpeechRecognizer? = null
    private var tts: TextToSpeech? = null
    private var ttsReady = false

    init {
        mainHandler.post { initTts("com.google.android.tts") }
    }

    private fun initTts(engine: String?) {
        val listener = TextToSpeech.OnInitListener { status ->
            if (status == TextToSpeech.SUCCESS) {
                tts?.language = Locale.US
                tts?.setOnUtteranceProgressListener(object : UtteranceProgressListener() {
                    override fun onStart(utteranceId: String?) {}
                    override fun onDone(utteranceId: String?) { emitJs("window.__asunaOnTtsDone && window.__asunaOnTtsDone();") }
                    @Deprecated("Deprecated")
                    override fun onError(utteranceId: String?) { emitJs("window.__asunaOnTtsDone && window.__asunaOnTtsDone();") }
                })
                ttsReady = true
            } else if (engine != null) {
                initTts(null)
            }
        }
        tts = if (engine != null) TextToSpeech(activity.applicationContext, listener, engine)
        else TextToSpeech(activity.applicationContext, listener)
    }

    private fun emitJs(script: String) {
        mainHandler.post { webView.evaluateJavascript(script, null) }
    }

    private fun jsQuote(value: String): String = JSONObject.quote(value)

    private fun findExternalRecognitionService(): ComponentName? {
        val intent = Intent("android.speech.RecognitionService")
        val services = activity.packageManager.queryIntentServices(intent, PackageManager.GET_META_DATA)
        val pick = services.firstOrNull {
            it.serviceInfo.packageName != activity.packageName &&
                it.serviceInfo.packageName.contains("google", ignoreCase = true)
        } ?: services.firstOrNull { it.serviceInfo.packageName != activity.packageName }
        return pick?.serviceInfo?.let { ComponentName(it.packageName, it.name) }
    }

    @JavascriptInterface
    fun requestMicPermission() {
        mainHandler.post {
            ActivityCompat.requestPermissions(activity, arrayOf(Manifest.permission.RECORD_AUDIO), 1001)
        }
    }

    @JavascriptInterface
    fun startStt(lang: String) {
        startSttInternal(lang, allowRetry = true)
    }

    private fun startSttInternal(lang: String, allowRetry: Boolean) {
        mainHandler.post {
            val hasMic = ContextCompat.checkSelfPermission(activity, Manifest.permission.RECORD_AUDIO) ==
                PackageManager.PERMISSION_GRANTED
            if (!hasMic) {
                ActivityCompat.requestPermissions(activity, arrayOf(Manifest.permission.RECORD_AUDIO), 1001)
                emitJs("window.__asunaOnSttError && window.__asunaOnSttError(${jsQuote("Allow Microphone permission, then tap mic again.")});")
                return@post
            }
            val provider = findExternalRecognitionService()
            if (provider == null) {
                emitJs("window.__asunaOnSttError && window.__asunaOnSttError(${jsQuote("No external speech engine installed (install Google Speech Services).")});")
                return@post
            }
            runCatching { recognizer?.destroy() }
            recognizer = null
            // 150ms settle avoids ColorOS ERROR_CLIENT / ERROR_RECOGNIZER_BUSY on first tap
            mainHandler.postDelayed({
                recognizer = SpeechRecognizer.createSpeechRecognizer(activity.applicationContext, provider).apply {
                    setRecognitionListener(object : RecognitionListener {
                        override fun onReadyForSpeech(params: Bundle?) {}
                        override fun onBeginningOfSpeech() {}
                        override fun onRmsChanged(rmsdB: Float) {}
                        override fun onBufferReceived(buffer: ByteArray?) {}
                        override fun onEndOfSpeech() {}
                        override fun onError(error: Int) {
                            runCatching { recognizer?.destroy() }
                            recognizer = null
                            if (allowRetry && (error == SpeechRecognizer.ERROR_RECOGNIZER_BUSY || error == SpeechRecognizer.ERROR_CLIENT)) {
                                startSttInternal(lang, allowRetry = false)
                                return
                            }
                            val msg = when (error) {
                                SpeechRecognizer.ERROR_NO_MATCH -> "Didn't catch that — try again"
                                SpeechRecognizer.ERROR_SPEECH_TIMEOUT -> "No speech detected"
                                SpeechRecognizer.ERROR_INSUFFICIENT_PERMISSIONS -> "Microphone permission needed"
                                else -> "Speech error ($error)"
                            }
                            emitJs("window.__asunaOnSttError && window.__asunaOnSttError(${jsQuote(msg)});")
                        }
                        override fun onResults(results: Bundle?) {
                            val text = results?.getStringArrayList(SpeechRecognizer.RESULTS_RECOGNITION)?.firstOrNull().orEmpty().trim()
                            emitJs("window.__asunaOnSttFinal && window.__asunaOnSttFinal(${jsQuote(text)});")
                        }
                        override fun onPartialResults(partialResults: Bundle?) {
                            val text = partialResults?.getStringArrayList(SpeechRecognizer.RESULTS_RECOGNITION)?.firstOrNull().orEmpty().trim()
                            if (text.isNotEmpty()) emitJs("window.__asunaOnSttPartial && window.__asunaOnSttPartial(${jsQuote(text)});")
                        }
                        override fun onEvent(eventType: Int, params: Bundle?) {}
                    })
                }
                val intent = Intent(RecognizerIntent.ACTION_RECOGNIZE_SPEECH).apply {
                    putExtra(RecognizerIntent.EXTRA_LANGUAGE_MODEL, RecognizerIntent.LANGUAGE_MODEL_FREE_FORM)
                    putExtra(RecognizerIntent.EXTRA_LANGUAGE, if (lang.isNotBlank()) lang else "en-US")
                    putExtra(RecognizerIntent.EXTRA_PARTIAL_RESULTS, true)
                    putExtra(RecognizerIntent.EXTRA_MAX_RESULTS, 1)
                    putExtra(RecognizerIntent.EXTRA_SPEECH_INPUT_COMPLETE_SILENCE_LENGTH_MILLIS, 1500L)
                }
                recognizer?.startListening(intent)
            }, 150L)
        }
    }

    @JavascriptInterface
    fun stopStt() {
        mainHandler.post {
            runCatching { recognizer?.cancel() }
        }
    }

    @JavascriptInterface
    fun ttsSpeak(text: String, rate: Double, pitch: Double) {
        mainHandler.post {
            if (!ttsReady || tts == null) {
                emitJs("window.__asunaOnTtsDone && window.__asunaOnTtsDone();")
                return@post
            }
            tts?.setSpeechRate(rate.toFloat().coerceIn(0.6f, 1.6f))
            tts?.setPitch(pitch.toFloat().coerceIn(0.6f, 1.6f))
            tts?.speak(text, TextToSpeech.QUEUE_FLUSH, null, UUID.randomUUID().toString())
        }
    }

    @JavascriptInterface
    fun ttsStop() {
        mainHandler.post { runCatching { tts?.stop() } }
    }

    @JavascriptInterface
    fun getPermissionsJson(): String {
        val nm = activity.getSystemService(Context.NOTIFICATION_SERVICE) as NotificationManager
        val pm = activity.getSystemService(Context.POWER_SERVICE) as PowerManager
        val rm = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) activity.getSystemService(RoleManager::class.java) else null
        val notifListeners = Settings.Secure.getString(activity.contentResolver, "enabled_notification_listeners").orEmpty()
        val a11yServices = Settings.Secure.getString(activity.contentResolver, Settings.Secure.ENABLED_ACCESSIBILITY_SERVICES).orEmpty()
        val obj = JSONObject().apply {
            put("mic", ContextCompat.checkSelfPermission(activity, Manifest.permission.RECORD_AUDIO) == PackageManager.PERMISSION_GRANTED)
            put("camera", ContextCompat.checkSelfPermission(activity, Manifest.permission.CAMERA) == PackageManager.PERMISSION_GRANTED)
            put("notifications", if (Build.VERSION.SDK_INT >= 33) ContextCompat.checkSelfPermission(activity, Manifest.permission.POST_NOTIFICATIONS) == PackageManager.PERMISSION_GRANTED else true)
            put("contacts", ContextCompat.checkSelfPermission(activity, Manifest.permission.READ_CONTACTS) == PackageManager.PERMISSION_GRANTED)
            put("calendar", ContextCompat.checkSelfPermission(activity, Manifest.permission.READ_CALENDAR) == PackageManager.PERMISSION_GRANTED)
            put("callPhone", ContextCompat.checkSelfPermission(activity, Manifest.permission.CALL_PHONE) == PackageManager.PERMISSION_GRANTED)
            put("overlay", Settings.canDrawOverlays(activity))
            put("accessibility", a11yServices.contains(activity.packageName))
            put("notifListener", notifListeners.contains(activity.packageName))
            put("defaultAssistant", if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) rm?.isRoleHeld(RoleManager.ROLE_ASSISTANT) == true else false)
            put("dnd", nm.isNotificationPolicyAccessGranted)
            put("writeSettings", Settings.System.canWrite(activity))
            put("batteryUnrestricted", pm.isIgnoringBatteryOptimizations(activity.packageName))
        }
        return obj.toString()
    }

    @JavascriptInterface
    fun openPermSettings(kind: String) {
        mainHandler.post {
            val intent = when (kind) {
                "accessibility" -> Intent(Settings.ACTION_ACCESSIBILITY_SETTINGS)
                "notifications" -> Intent(Settings.ACTION_NOTIFICATION_LISTENER_SETTINGS)
                "overlay" -> Intent(Settings.ACTION_MANAGE_OVERLAY_PERMISSION, Uri.parse("package:${activity.packageName}"))
                "write_settings" -> Intent(Settings.ACTION_MANAGE_WRITE_SETTINGS, Uri.parse("package:${activity.packageName}"))
                "dnd" -> Intent(Settings.ACTION_NOTIFICATION_POLICY_ACCESS_SETTINGS)
                "battery" -> Intent(Settings.ACTION_IGNORE_BATTERY_OPTIMIZATION_SETTINGS)
                "assistant" -> Intent(Settings.ACTION_VOICE_INPUT_SETTINGS)
                else -> Intent(Settings.ACTION_APPLICATION_DETAILS_SETTINGS, Uri.parse("package:${activity.packageName}"))
            }.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
            runCatching { activity.startActivity(intent) }
        }
    }
}
"""

# Preserves Tauri's RustWebChromeClient 100% intact (fixes MIC-3!)
MAIN_ACTIVITY_OVERRIDE = """
    override fun onWebViewCreate(webView: WebView) {
        super.onWebViewCreate(webView)
        webView.settings.mediaPlaybackRequiresUserGesture = false
        webView.addJavascriptInterface(AsunaNativeBridge(this, webView), "AsunaNative")
    }
"""


def patch_manifest() -> None:
    txt = MANIFEST.read_text(encoding="utf-8")
    perm_lines = "\n".join(
        f'    <uses-permission android:name="{p}" />'
        for p in PERMISSIONS
        if p not in txt
    )
    if perm_lines:
        txt = txt.replace("</manifest>", perm_lines + "\n</manifest>")
    if "android.speech.RecognitionService" not in txt:
        txt = txt.replace("</manifest>", QUERIES_XML + "\n</manifest>")
    if "android:usesCleartextTraffic" not in txt:
        txt = txt.replace("<application", '<application android:usesCleartextTraffic="true"', 1)
    if 'android:allowBackup="true"' in txt:
        txt = txt.replace('android:allowBackup="true"', 'android:allowBackup="false"')
    elif "android:allowBackup=" not in txt:
        txt = txt.replace("<application", '<application android:allowBackup="false"', 1)
    if "AsunaVoiceInteractionService" not in txt:
        txt = txt.replace("</application>", SERVICE_XML + "    </application>")
    MANIFEST.write_text(txt, encoding="utf-8")
    print("Patched AndroidManifest.xml")


def write_xml_and_services() -> None:
    RES_XML.mkdir(parents=True, exist_ok=True)
    res_values = ROOT / "res" / "values"
    res_values.mkdir(parents=True, exist_ok=True)
    (res_values / "asuna_strings.xml").write_text(
        '<?xml version="1.0" encoding="utf-8"?>\n'
        '<resources>\n'
        '    <string name="asuna_a11y_desc">Hands-free screen control and UI verification for Asuna</string>\n'
        '</resources>\n',
        encoding="utf-8",
    )
    (RES_XML / "voice_interaction_service.xml").write_text(VOICE_INTERACTION_XML, encoding="utf-8")
    (RES_XML / "accessibility_config.xml").write_text(ACCESSIBILITY_XML, encoding="utf-8")
    JAVA_ROOT.mkdir(parents=True, exist_ok=True)
    (JAVA_ROOT / "AsunaServices.kt").write_text(ASUNA_SERVICES_KT, encoding="utf-8")
    (JAVA_ROOT / "AsunaNativeBridge.kt").write_text(ASUNA_NATIVE_BRIDGE_KT, encoding="utf-8")
    print("Wrote res/xml configs, AsunaServices.kt, and AsunaNativeBridge.kt")


def patch_main_activity() -> None:
    matches = list((ROOT / "java").rglob("MainActivity.kt"))
    if not matches:
        print("MainActivity.kt not found")
        return
    p = matches[0]
    txt = p.read_text(encoding="utf-8")
    if "AsunaNativeBridge" in txt:
        print("MainActivity.kt already patched")
        return
    imports = "import android.webkit.WebView\n"
    idx = txt.find("import ")
    if idx != -1:
        txt = txt[:idx] + imports + txt[idx:]
    end_idx = txt.rfind("}")
    if end_idx != -1:
        txt = txt[:end_idx] + MAIN_ACTIVITY_OVERRIDE + "}\n"
    p.write_text(txt, encoding="utf-8")
    print("Patched", p)


if __name__ == "__main__":
    patch_manifest()
    write_xml_and_services()
    patch_main_activity()
