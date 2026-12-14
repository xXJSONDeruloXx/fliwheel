package io.github.fliwheel

import android.annotation.SuppressLint
import android.app.Presentation
import android.content.Context
import android.hardware.display.DisplayManager
import android.os.Bundle
import android.os.VibrationEffect
import android.os.Vibrator
import android.os.VibratorManager
import android.view.Display
import android.view.InputDevice
import android.view.KeyEvent
import android.view.MotionEvent
import android.view.WindowManager
import android.webkit.JavascriptInterface
import android.webkit.WebView
import androidx.activity.OnBackPressedCallback
import androidx.core.view.WindowCompat
import androidx.core.view.WindowInsetsCompat
import androidx.core.view.WindowInsetsControllerCompat

class MainActivity : TauriActivity() {
  private var webView: WebView? = null
  private var wheel: WheelPresentation? = null
  /** The page the second screen shows, kept while the app is in the background. */
  private var wheelUrl: String? = null

  // Controller state in the page's standard-gamepad layout: a bit per button
  // (0 A, 1 B, 2 X, 3 Y, 4 L1, 5 R1, 6 L2, 7 R2, 8 Select, 9 Start, 10 L3, 11 R3,
  // 12-15 D-pad up, down, left, right) and the two sticks' four axes.
  private var keyButtons = 0
  private var hatButtons = 0
  private var triggerButtons = 0
  private val axes = FloatArray(4)

  override fun onCreate(savedInstanceState: Bundle?) {
    super.onCreate(savedInstanceState)
    // A game has no touch for minutes at a time: keep the screen on.
    window.addFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON)
    immersive()
    // Back opens the game's pause menu, closes a sheet or settings, and only leaves the
    // app from the library itself.
    onBackPressedDispatcher.addCallback(this, object : OnBackPressedCallback(true) {
      override fun handleOnBackPressed() = handleBack()
    })
  }

  fun handleBack() {
    val wv = webView
    if (wv == null) { moveTaskToBack(true); return }
    wv.evaluateJavascript("(window.__fwBack&&window.__fwBack())?'1':'0'") { r ->
      if (r?.contains("1") != true) moveTaskToBack(true)
    }
  }

  // Sleep, the home screen or another app: pause the game and silence it. Android keeps the
  // WebView's audio and timers running otherwise, so the game played on with its music looping.
  override fun onPause() {
    suspendPage(true)
    super.onPause()
  }

  override fun onResume() {
    super.onResume()
    suspendPage(false)
  }

  // Home or another app: the wheel's window on the second screen belongs to this app and
  // would stay up over the other screen's launcher. Take it down while the app is away and
  // put it back on return (the page there asks the game screen for its state as it loads).
  override fun onStop() {
    wheel?.dismiss()
    wheel = null
    super.onStop()
  }

  override fun onStart() {
    super.onStart()
    val url = wheelUrl ?: return
    if (wheel != null) return
    val d = secondDisplay() ?: return
    wheel = WheelPresentation(this, d, url).also { it.show() }
  }

  /** The game page may be the library's `player` iframe or the window itself. */
  private fun suspendPage(asleep: Boolean) {
    webView?.evaluateJavascript(
      "(function(){var f=document.getElementById('player');" +
        "var w=(f&&f.contentWindow&&f.contentWindow.__fwSuspend)?f.contentWindow:window;" +
        "if(w.__fwSuspend)w.__fwSuspend($asleep);})()", null
    )
  }

  override fun onWindowFocusChanged(hasFocus: Boolean) {
    super.onWindowFocusChanged(hasFocus)
    if (hasFocus) immersive()
  }

  /** Full screen: the status and navigation bars stay hidden until swiped in. */
  private fun immersive() {
    WindowCompat.setDecorFitsSystemWindows(window, false)
    val c = WindowInsetsControllerCompat(window, window.decorView)
    c.hide(WindowInsetsCompat.Type.systemBars())
    c.systemBarsBehavior = WindowInsetsControllerCompat.BEHAVIOR_SHOW_TRANSIENT_BARS_BY_SWIPE
  }

  @SuppressLint("SetJavaScriptEnabled", "JavascriptInterface")
  override fun onWebViewCreate(webView: WebView) {
    super.onWebViewCreate(webView)
    this.webView = webView
    // Games start their music themselves, not from a tap.
    webView.settings.mediaPlaybackRequiresUserGesture = false
    webView.addJavascriptInterface(Native(), "FliwheelNative")
  }

  override fun onDestroy() {
    wheel?.dismiss()
    wheel = null
    super.onDestroy()
  }

  private fun vibrator(): Vibrator? =
    if (android.os.Build.VERSION.SDK_INT >= 31) {
      (getSystemService(Context.VIBRATOR_MANAGER_SERVICE) as VibratorManager).defaultVibrator
    } else {
      @Suppress("DEPRECATION")
      getSystemService(Context.VIBRATOR_SERVICE) as Vibrator
    }

  private fun secondDisplay(): Display? {
    val dm = getSystemService(Context.DISPLAY_SERVICE) as DisplayManager
    val mine = window.decorView.display?.displayId ?: Display.DEFAULT_DISPLAY
    return dm.getDisplays(DisplayManager.DISPLAY_CATEGORY_PRESENTATION).firstOrNull { it.displayId != mine }
      ?: dm.displays.firstOrNull { it.displayId != mine && it.state == Display.STATE_ON }
  }

  /** What the page can ask of the app. Called on a binder thread. */
  /** The package installer reports back here: show its confirmation, or say how it ended. */
  override fun onNewIntent(intent: android.content.Intent) {
    super.onNewIntent(intent)
    if (intent.action != INSTALL_ACTION) return
    val status = intent.getIntExtra(android.content.pm.PackageInstaller.EXTRA_STATUS, -999)
    if (status == android.content.pm.PackageInstaller.STATUS_PENDING_USER_ACTION) {
      @Suppress("DEPRECATION")
      val confirm = intent.getParcelableExtra<android.content.Intent>(android.content.Intent.EXTRA_INTENT)
      if (confirm != null) startActivity(confirm)
    } else if (status != android.content.pm.PackageInstaller.STATUS_SUCCESS) {
      val msg = intent.getStringExtra(android.content.pm.PackageInstaller.EXTRA_STATUS_MESSAGE) ?: "status $status"
      val js = org.json.JSONObject.quote("The update was not installed: $msg")
      webView?.evaluateJavascript("window.__fwUpdateFailed&&window.__fwUpdateFailed($js)", null)
    }
  }

  companion object {
    const val INSTALL_ACTION = "io.github.fliwheel.INSTALL_UPDATE"
    const val MUSIC_REQUEST = 41
  }

  /** Reading songs in shared storage: audio files on Android 13 and later, storage before. */
  private val musicPermission: String
    get() = if (android.os.Build.VERSION.SDK_INT >= 33) android.Manifest.permission.READ_MEDIA_AUDIO
    else android.Manifest.permission.READ_EXTERNAL_STORAGE

  fun hasMusicPermission(): Boolean =
    checkSelfPermission(musicPermission) == android.content.pm.PackageManager.PERMISSION_GRANTED

  /** Android's own answer to the request: tell the page. */
  @Deprecated("Deprecated in Java")
  override fun onRequestPermissionsResult(requestCode: Int, permissions: Array<out String>, grantResults: IntArray) {
    super.onRequestPermissionsResult(requestCode, permissions, grantResults)
    if (requestCode != MUSIC_REQUEST) return
    val granted = hasMusicPermission()
    if (!granted && !shouldShowRequestPermissionRationale(musicPermission)) {
      // Turned down for good: only the app's settings page can allow it now.
      startActivity(
        android.content.Intent(
          android.provider.Settings.ACTION_APPLICATION_DETAILS_SETTINGS,
          android.net.Uri.parse("package:$packageName")
        )
      )
    }
    webView?.evaluateJavascript("window.__fwMusicAccess&&window.__fwMusicAccess($granted)", null)
  }

  inner class Native {
    /**
     * Install a downloaded fliwheel APK (Software Update): hands it to Android's package
     * installer, which asks the player to confirm. The first time, Android asks to allow
     * installs from fliwheel; returns false then, and the page says to try again.
     */
    @JavascriptInterface
    fun installApk(path: String): Boolean {
      val file = java.io.File(path)
      if (!file.isFile) return false
      if (android.os.Build.VERSION.SDK_INT >= 26 && !packageManager.canRequestPackageInstalls()) {
        runOnUiThread {
          startActivity(
            android.content.Intent(
              android.provider.Settings.ACTION_MANAGE_UNKNOWN_APP_SOURCES,
              android.net.Uri.parse("package:$packageName")
            )
          )
        }
        return false
      }
      val installer = packageManager.packageInstaller
      val params = android.content.pm.PackageInstaller.SessionParams(
        android.content.pm.PackageInstaller.SessionParams.MODE_FULL_INSTALL
      )
      val id = installer.createSession(params)
      installer.openSession(id).use { session ->
        file.inputStream().use { input ->
          session.openWrite("fliwheel.apk", 0, file.length()).use { out ->
            input.copyTo(out)
            session.fsync(out)
          }
        }
        val back = android.content.Intent(this@MainActivity, MainActivity::class.java).setAction(INSTALL_ACTION)
        val flags = android.app.PendingIntent.FLAG_UPDATE_CURRENT or
          (if (android.os.Build.VERSION.SDK_INT >= 31) android.app.PendingIntent.FLAG_MUTABLE else 0)
        val pending = android.app.PendingIntent.getActivity(this@MainActivity, 0, back, flags)
        session.commit(pending.intentSender)
      }
      return true
    }

    @JavascriptInterface
    fun hasSecondDisplay(): Boolean = secondDisplay() != null

    /** Whether fliwheel may read songs in shared storage (the Music folder). */
    @JavascriptInterface
    fun hasMusicAccess(): Boolean = hasMusicPermission()

    /** Ask for it; the answer reaches the page as `__fwMusicAccess(granted)`. */
    @JavascriptInterface
    fun requestMusicAccess() {
      runOnUiThread {
        if (hasMusicPermission()) {
          webView?.evaluateJavascript("window.__fwMusicAccess&&window.__fwMusicAccess(true)", null)
        } else {
          requestPermissions(arrayOf(musicPermission), MUSIC_REQUEST)
        }
      }
    }

    /** Show `url` (the wheel page) full screen on the second display. */
    @JavascriptInterface
    fun showWheel(url: String) {
      runOnUiThread {
        val d = secondDisplay() ?: return@runOnUiThread
        wheel?.dismiss()
        wheelUrl = url
        wheel = WheelPresentation(this@MainActivity, d, url).also { it.show() }
      }
    }

    @JavascriptInterface
    fun hideWheel() {
      runOnUiThread {
        wheel?.dismiss()
        wheel = null
        wheelUrl = null
      }
    }

    /** "tick" as the wheel turns, "press" for a button. */
    @JavascriptInterface
    fun haptic(kind: String) {
      val v = vibrator() ?: return
      if (!v.hasVibrator()) return
      val effect = if (android.os.Build.VERSION.SDK_INT >= 29) {
        VibrationEffect.createPredefined(if (kind == "tick") VibrationEffect.EFFECT_TICK else VibrationEffect.EFFECT_CLICK)
      } else {
        VibrationEffect.createOneShot(if (kind == "tick") 6L else 14L, VibrationEffect.DEFAULT_AMPLITUDE)
      }
      v.vibrate(effect)
    }

    /** The game screen's settings changed: tell the wheel screen. */
    @JavascriptInterface
    fun toWheel(json: String) {
      runOnUiThread { wheel?.webView?.evaluateJavascript("window.__fwSync&&window.__fwSync($json)", null) }
    }

    /** The wheel screen's settings changed: tell the game (in the library's frame). */
    @JavascriptInterface
    fun fromWheel(json: String) {
      runOnUiThread {
        // The game in the library's frame, or (the iPod interface) this page itself.
        webView?.evaluateJavascript(
          "(function(){var f=document.getElementById('player');" +
            "if(f&&f.contentWindow&&f.contentWindow.__fwSync)f.contentWindow.__fwSync($json);" +
            "else if(window.__fwSync)window.__fwSync($json);})()", null
        )
      }
    }

    /** The wheel screen's menu button: open the game's pause menu. */
    @JavascriptInterface
    fun pause() {
      runOnUiThread {
        webView?.evaluateJavascript(
          "(function(){var f=document.getElementById('player');" +
            "(f&&f.contentWindow?f.contentWindow:window).postMessage({fliwheel:'pause'},'*');})()", null
        )
      }
    }
  }

  /** The click wheel alone, on the second screen of a dual-screen handheld. */
  class WheelPresentation(private val activity: MainActivity, display: Display, private val url: String) :
    Presentation(activity, display) {
    var webView: WebView? = null

    // A touch on this screen moves Android's input focus here, and with it Back and the
    // controller: neither may close this window, and both belong to the game.
    override fun dispatchKeyEvent(event: KeyEvent): Boolean {
      if (event.keyCode == KeyEvent.KEYCODE_BACK) {
        if (event.action == KeyEvent.ACTION_UP) activity.handleBack()
        return true
      }
      return activity.padKey(event) || super.dispatchKeyEvent(event)
    }

    override fun dispatchGenericMotionEvent(event: MotionEvent): Boolean =
      activity.padMotion(event) || super.dispatchGenericMotionEvent(event)

    @SuppressLint("SetJavaScriptEnabled", "JavascriptInterface")
    override fun onCreate(savedInstanceState: Bundle?) {
      super.onCreate(savedInstanceState)
      setCancelable(false)
      val wv = WebView(context)
      webView = wv
      wv.settings.javaScriptEnabled = true
      wv.settings.domStorageEnabled = true
      wv.addJavascriptInterface(activity.Native(), "FliwheelNative")
      // Black until the wheel page draws, not a white flash on the second screen.
      wv.setBackgroundColor(android.graphics.Color.BLACK)
      wv.loadUrl(url)
      setContentView(wv)
      window?.let {
        WindowCompat.setDecorFitsSystemWindows(it, false)
        val c = WindowInsetsControllerCompat(it, it.decorView)
        c.hide(WindowInsetsCompat.Type.systemBars())
        c.systemBarsBehavior = WindowInsetsControllerCompat.BEHAVIOR_SHOW_TRANSIENT_BARS_BY_SWIPE
      }
    }
  }

  private fun isPad(source: Int): Boolean =
    source and InputDevice.SOURCE_GAMEPAD == InputDevice.SOURCE_GAMEPAD ||
      source and InputDevice.SOURCE_JOYSTICK == InputDevice.SOURCE_JOYSTICK ||
      source and InputDevice.SOURCE_DPAD == InputDevice.SOURCE_DPAD

  private fun bitFor(keyCode: Int): Int = when (keyCode) {
    KeyEvent.KEYCODE_BUTTON_A -> 0
    KeyEvent.KEYCODE_BUTTON_B -> 1
    KeyEvent.KEYCODE_BUTTON_X -> 2
    KeyEvent.KEYCODE_BUTTON_Y -> 3
    KeyEvent.KEYCODE_BUTTON_L1 -> 4
    KeyEvent.KEYCODE_BUTTON_R1 -> 5
    KeyEvent.KEYCODE_BUTTON_L2 -> 6
    KeyEvent.KEYCODE_BUTTON_R2 -> 7
    KeyEvent.KEYCODE_BUTTON_SELECT -> 8
    KeyEvent.KEYCODE_BUTTON_START -> 9
    KeyEvent.KEYCODE_BUTTON_THUMBL -> 10
    KeyEvent.KEYCODE_BUTTON_THUMBR -> 11
    KeyEvent.KEYCODE_DPAD_UP -> 12
    KeyEvent.KEYCODE_DPAD_DOWN -> 13
    KeyEvent.KEYCODE_DPAD_LEFT -> 14
    KeyEvent.KEYCODE_DPAD_RIGHT -> 15
    KeyEvent.KEYCODE_DPAD_CENTER -> 0
    else -> -1
  }

  private fun push() {
    val b = keyButtons or hatButtons or triggerButtons
    webView?.evaluateJavascript(
      "window.__fwPad&&window.__fwPad($b,[${axes[0]},${axes[1]},${axes[2]},${axes[3]}])", null
    )
  }

  override fun dispatchKeyEvent(event: KeyEvent): Boolean = padKey(event) || super.dispatchKeyEvent(event)

  override fun dispatchGenericMotionEvent(event: MotionEvent): Boolean =
    padMotion(event) || super.dispatchGenericMotionEvent(event)

  /** A controller button: hand it to the page. True when it was one. */
  fun padKey(event: KeyEvent): Boolean {
    val bit = bitFor(event.keyCode)
    if (bit >= 0 && isPad(event.source)) {
      when (event.action) {
        KeyEvent.ACTION_DOWN -> keyButtons = keyButtons or (1 shl bit)
        KeyEvent.ACTION_UP -> keyButtons = keyButtons and (1 shl bit).inv()
      }
      push()
      return true
    }
    return false
  }

  /** A controller stick, hat or trigger: hand it to the page. True when it was one. */
  fun padMotion(event: MotionEvent): Boolean {
    if (event.source and InputDevice.SOURCE_JOYSTICK == InputDevice.SOURCE_JOYSTICK &&
      event.action == MotionEvent.ACTION_MOVE
    ) {
      axes[0] = event.getAxisValue(MotionEvent.AXIS_X)
      axes[1] = event.getAxisValue(MotionEvent.AXIS_Y)
      axes[2] = event.getAxisValue(MotionEvent.AXIS_Z)
      axes[3] = event.getAxisValue(MotionEvent.AXIS_RZ)
      val hx = event.getAxisValue(MotionEvent.AXIS_HAT_X)
      val hy = event.getAxisValue(MotionEvent.AXIS_HAT_Y)
      hatButtons = (if (hy < -0.5f) 1 shl 12 else 0) or (if (hy > 0.5f) 1 shl 13 else 0) or
        (if (hx < -0.5f) 1 shl 14 else 0) or (if (hx > 0.5f) 1 shl 15 else 0)
      val lt = maxOf(event.getAxisValue(MotionEvent.AXIS_LTRIGGER), event.getAxisValue(MotionEvent.AXIS_BRAKE))
      val rt = maxOf(event.getAxisValue(MotionEvent.AXIS_RTRIGGER), event.getAxisValue(MotionEvent.AXIS_GAS))
      triggerButtons = (if (lt > 0.5f) 1 shl 6 else 0) or (if (rt > 0.5f) 1 shl 7 else 0)
      push()
      return true
    }
    return false
  }
}
