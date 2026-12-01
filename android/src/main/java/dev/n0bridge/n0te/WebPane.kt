package dev.n0bridge.n0te

import android.content.Context
import android.graphics.Color
import android.net.Uri
import android.view.ViewGroup
import android.webkit.WebChromeClient
import android.webkit.WebResourceRequest
import android.webkit.WebView
import android.webkit.WebViewClient
import android.widget.FrameLayout
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue

/** Which links stay in n0te's web pane and which go to the system (pure: tested on the JVM). */
object WebLinks {
    /** A web page: shown in the pane. */
    fun isWeb(url: String): Boolean = url.trim().lowercase().let { it.startsWith("https://") || it.startsWith("http://") }

    /** Handed to the system when a page links to it (mail, phone, maps, the store); anything else is dropped. */
    fun goesOutside(url: String): Boolean = url.trim().lowercase().let { u -> OUTSIDE.any { u.startsWith(it) } }

    private val OUTSIDE = listOf("mailto:", "tel:", "geo:", "market:")
}

/**
 * A web page beside a notebook, as a pane of the split screen: a link in a PDF followed with
 * Einstellungen › Seiten & Ansicht › Links in PDFs öffnen: Daneben. Web pages only; mail,
 * phone and store links on it go to the system ([outside]), downloads too. No access to files
 * or content, no bridge from the page into n0te.
 */
class WebPane(context: Context, url: String, private val outside: (Uri) -> Unit) {
    var title by mutableStateOf(url)
    var url by mutableStateOf(url)
    /** Loading: 0–100. */
    var progress by mutableIntStateOf(0)
    var canBack by mutableStateOf(false)
    /** Its place in the split: 0 left (top when upright), 1 right (bottom). */
    var slot = 1

    val web: WebView = WebView(context).apply {
        settings.javaScriptEnabled = true
        settings.domStorageEnabled = true
        settings.allowFileAccess = false
        settings.allowContentAccess = false
        settings.builtInZoomControls = true
        settings.displayZoomControls = false
        settings.loadWithOverviewMode = true
        settings.useWideViewPort = true
        settings.setSupportMultipleWindows(false)
        webViewClient = object : WebViewClient() {
            override fun shouldOverrideUrlLoading(view: WebView, request: WebResourceRequest): Boolean {
                val u = request.url.toString()
                if (WebLinks.isWeb(u)) return false
                if (WebLinks.goesOutside(u)) outside(request.url)
                return true
            }

            override fun doUpdateVisitedHistory(view: WebView, url: String?, isReload: Boolean) {
                url?.let { this@WebPane.url = it }
                this@WebPane.canBack = view.canGoBack()
            }

            override fun onPageFinished(view: WebView, url: String?) {
                this@WebPane.canBack = view.canGoBack()
                view.title?.takeIf { it.isNotBlank() }?.let { this@WebPane.title = it }
            }
        }
        webChromeClient = object : WebChromeClient() {
            override fun onProgressChanged(view: WebView, newProgress: Int) { this@WebPane.progress = newProgress }
            override fun onReceivedTitle(view: WebView, t: String?) { if (!t.isNullOrBlank()) this@WebPane.title = t }
        }
        setDownloadListener { u, _, _, _, _ -> if (WebLinks.isWeb(u)) outside(Uri.parse(u)) }
        loadUrl(url)
    }

    /** What the split lays out: the page, below room for the tool bar and the head ([topRoom]). */
    val container = FrameLayout(context).apply {
        // Behind the tool bar and the head: black like the split around it (white was a band).
        setBackgroundColor(Color.BLACK)
        addView(web, FrameLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.MATCH_PARENT))
    }

    fun load(u: String) {
        url = u
        title = u
        web.loadUrl(u)
    }

    fun back(): Boolean = if (web.canGoBack()) { web.goBack(); true } else false

    fun reload() = web.reload()

    /** Room at the pane's top (px) for what lies over it: the tool bar and this pane's head. */
    fun topRoom(px: Int) {
        val p = px.coerceAtLeast(0)
        if (container.paddingTop != p) container.setPadding(0, p, 0, 0)
    }

    fun pause() = web.onPause()
    fun resume() = web.onResume()

    fun destroy() {
        web.stopLoading()
        (web.parent as? ViewGroup)?.removeView(web)
        web.destroy()
    }
}
