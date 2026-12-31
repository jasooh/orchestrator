package app.planner.desktop

import android.Manifest
import android.graphics.Color
import android.os.Build
import android.os.Bundle
import android.os.Handler
import android.os.Looper
import android.view.View
import android.view.WindowManager
import android.webkit.WebView
import androidx.activity.OnBackPressedCallback
import androidx.activity.SystemBarStyle
import androidx.activity.enableEdgeToEdge
import androidx.core.view.ViewCompat
import androidx.core.view.WindowInsetsCompat

class MainActivity : TauriActivity() {
  private val clock = Handler(Looper.getMainLooper())
  private val look =
    object : Runnable {
      override fun run() {
        Alerts.soon(this@MainActivity)
        clock.postDelayed(this, 30_000)
      }
    }

  override fun onCreate(savedInstanceState: Bundle?) {
    Native.start(this)
    val dark = SystemBarStyle.light(Color.TRANSPARENT, Color.TRANSPARENT)
    enableEdgeToEdge(dark, dark)
    super.onCreate(savedInstanceState)
    // Nothing of it in the list of recent apps.
    if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
      setRecentsScreenshotEnabled(false)
    } else {
      window.addFlags(WindowManager.LayoutParams.FLAG_SECURE)
    }
    // Clear of the clock, the camera and the keyboard.
    val content = findViewById<View>(android.R.id.content)
    content.setBackgroundColor(Color.WHITE)
    ViewCompat.setOnApplyWindowInsetsListener(content) { view, insets ->
      val taken =
        insets.getInsets(
          WindowInsetsCompat.Type.systemBars() or WindowInsetsCompat.Type.displayCutout() or WindowInsetsCompat.Type.ime()
        )
      view.setPadding(taken.left, taken.top, taken.right, taken.bottom)
      WindowInsetsCompat.CONSUMED
    }
    if (!Alerts.allowed(this) && savedInstanceState == null) {
      requestPermissions(arrayOf(Manifest.permission.POST_NOTIFICATIONS)) {}
    }
    Alerts.follow(this)
  }

  override fun onWebViewCreate(webView: WebView) {
    onBackPressedDispatcher.addCallback(
      this,
      object : OnBackPressedCallback(true) {
        override fun handleOnBackPressed() {
          webView.evaluateJavascript("window.back?.()") { closed -> if (closed != "true") moveTaskToBack(true) }
        }
      },
    )
  }

  override fun onResume() {
    super.onResume()
    Native.seen(true, Alerts.allowed(this))
    clock.post(look)
  }

  override fun onPause() {
    Native.seen(false, Alerts.allowed(this))
    clock.removeCallbacks(look)
    super.onPause()
  }

  override fun onStop() {
    super.onStop()
    // Something may be due sooner than before.
    Alerts.soon(this)
  }
}
