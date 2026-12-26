#!/usr/bin/env python3
"""Patch generated Tauri Android project (`src-tauri/gen/android`) with:
- Full companion permissions + usesCleartextTraffic
- MainActivity WebView autoplay TTS fix & mic/camera onPermissionRequest
- Native Android system services so Asuna appears in:
    * Default Digital Assistant menu (VoiceInteractionService)
    * Accessibility menu (AccessibilityService)
    * Notification Access menu (NotificationListenerService)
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
    "android.permission.WRITE_SETTINGS",
    "android.permission.ACCESS_NOTIFICATION_POLICY",
]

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
    android:notificationTimeout="100" />
"""

ASUNA_SERVICES_KT = """package com.meuxe.app

import android.accessibilityservice.AccessibilityService
import android.content.Context
import android.content.Intent
import android.os.Bundle
import android.service.notification.NotificationListenerService
import android.service.notification.StatusBarNotification
import android.service.voice.VoiceInteractionService
import android.service.voice.VoiceInteractionSession
import android.service.voice.VoiceInteractionSessionService
import android.speech.RecognitionService
import android.view.accessibility.AccessibilityEvent

class AsunaVoiceInteractionService : VoiceInteractionService()

class AsunaVoiceInteractionSessionService : VoiceInteractionSessionService() {
    override fun onNewSession(args: Bundle?): VoiceInteractionSession =
        AsunaVoiceInteractionSession(this)
}

class AsunaVoiceInteractionSession(context: Context) : VoiceInteractionSession(context) {
    override fun onShow(args: Bundle?, showFlags: Int) {
        super.onShow(args, showFlags)
        val launch = Intent(context, MainActivity::class.java).apply {
            addFlags(Intent.FLAG_ACTIVITY_NEW_TASK or Intent.FLAG_ACTIVITY_SINGLE_TOP)
        }
        context.startActivity(launch)
        hide()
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
    override fun onNotificationPosted(sbn: StatusBarNotification?) {}
    override fun onListenerDisconnected() {
        if (instance === this) instance = null
        super.onListenerDisconnected()
    }
    companion object {
        @Volatile
        var instance: AsunaNotificationService? = null
    }
}
"""

MAIN_ACTIVITY_OVERRIDE = """
    override fun onWebViewCreate(webView: WebView) {
        super.onWebViewCreate(webView)
        webView.settings.mediaPlaybackRequiresUserGesture = false
        val baseClient = webView.webChromeClient
        webView.webChromeClient = object : WebChromeClient() {
            override fun onPermissionRequest(request: PermissionRequest) {
                runOnUiThread {
                    val allowed = request.resources.filter {
                        it == PermissionRequest.RESOURCE_AUDIO_CAPTURE ||
                        it == PermissionRequest.RESOURCE_VIDEO_CAPTURE
                    }.toTypedArray()
                    if (allowed.isNotEmpty()) request.grant(allowed) else request.deny()
                }
            }
            override fun onProgressChanged(view: WebView?, newProgress: Int) {
                baseClient?.onProgressChanged(view, newProgress)
            }
        }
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
    if "android:usesCleartextTraffic" not in txt:
        txt = txt.replace("<application", '<application android:usesCleartextTraffic="true"', 1)
    if "AsunaVoiceInteractionService" not in txt:
        txt = txt.replace("</application>", SERVICE_XML + "    </application>")
    MANIFEST.write_text(txt, encoding="utf-8")
    print("Patched AndroidManifest.xml")


def write_xml_and_services() -> None:
    RES_XML.mkdir(parents=True, exist_ok=True)
    (RES_XML / "voice_interaction_service.xml").write_text(VOICE_INTERACTION_XML, encoding="utf-8")
    (RES_XML / "accessibility_config.xml").write_text(ACCESSIBILITY_XML, encoding="utf-8")
    JAVA_ROOT.mkdir(parents=True, exist_ok=True)
    (JAVA_ROOT / "AsunaServices.kt").write_text(ASUNA_SERVICES_KT, encoding="utf-8")
    print("Wrote res/xml configs and AsunaServices.kt")


def patch_main_activity() -> None:
    matches = list((ROOT / "java").rglob("MainActivity.kt"))
    if not matches:
        print("MainActivity.kt not found")
        return
    p = matches[0]
    txt = p.read_text(encoding="utf-8")
    if "mediaPlaybackRequiresUserGesture" in txt:
        print("MainActivity.kt already patched")
        return
    imports = (
        "import android.webkit.PermissionRequest\n"
        "import android.webkit.WebChromeClient\n"
        "import android.webkit.WebView\n"
    )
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
