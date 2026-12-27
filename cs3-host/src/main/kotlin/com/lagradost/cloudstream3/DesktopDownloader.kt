package com.lagradost.cloudstream3

import okhttp3.OkHttpClient
import okhttp3.RequestBody
import okhttp3.RequestBody.Companion.toRequestBody
import org.schabi.newpipe.extractor.downloader.Downloader
import org.schabi.newpipe.extractor.downloader.Request
import org.schabi.newpipe.extractor.downloader.Response
import org.schabi.newpipe.extractor.exceptions.ReCaptchaException
import java.util.concurrent.TimeUnit

/**
 * JVM desktop NewPipeExtractor downloader mirroring CloudStream APK's `DownloaderTestImpl.kt`.
 * Required by `NewPipe.init(...)` so plugins using NewPipeExtractor do not throw NPE.
 */
class DesktopDownloader(
    builder: OkHttpClient.Builder = OkHttpClient.Builder(),
) : Downloader() {
    private val client: OkHttpClient = builder.readTimeout(30, TimeUnit.SECONDS).build()

    override fun execute(request: Request): Response {
        val body: RequestBody? = request.dataToSend()?.let { it.toRequestBody(null, 0, it.size) }
        val reqBuilder = okhttp3.Request.Builder()
            .method(request.httpMethod(), body)
            .url(request.url())
            .addHeader("User-Agent", USER_AGENT)

        for ((name, values) in request.headers()) {
            if (values.size > 1) {
                reqBuilder.removeHeader(name)
                values.forEach { reqBuilder.addHeader(name, it) }
            } else if (values.size == 1) {
                reqBuilder.header(name, values[0])
            }
        }

        val response = client.newCall(reqBuilder.build()).execute()
        if (response.code == 429) {
            response.close()
            throw ReCaptchaException("reCaptcha Challenge requested", request.url())
        }
        val text = response.body.string()
        return Response(
            response.code,
            response.message,
            response.headers.toMultimap(),
            text,
            response.request.url.toString(),
        )
    }
}
