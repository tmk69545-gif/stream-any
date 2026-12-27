package com.streamany.host

import android.content.Context
import com.googlecode.d2j.Method
import com.googlecode.d2j.dex.Dex2jar
import com.googlecode.d2j.dex.DexExceptionHandler
import com.googlecode.d2j.node.DexMethodNode
import com.googlecode.d2j.reader.MultiDexFileReader
import com.lagradost.cloudstream3.APIHolder
import com.lagradost.cloudstream3.AnimeLoadResponse
import com.lagradost.cloudstream3.CloudStreamApp
import com.lagradost.cloudstream3.DesktopDownloader
import com.lagradost.cloudstream3.Episode
import com.lagradost.cloudstream3.LiveStreamLoadResponse
import com.lagradost.cloudstream3.LoadResponse
import com.lagradost.cloudstream3.MainAPI
import com.lagradost.cloudstream3.MainPageRequest
import com.lagradost.cloudstream3.MovieLoadResponse
import com.lagradost.cloudstream3.SearchResponse
import com.lagradost.cloudstream3.SubtitleFile
import com.lagradost.cloudstream3.TvSeriesLoadResponse
import com.lagradost.cloudstream3.app
import com.lagradost.cloudstream3.insecureApp
import com.lagradost.cloudstream3.plugins.BasePlugin
import com.lagradost.cloudstream3.plugins.Plugin
import com.lagradost.cloudstream3.utils.ExtractorLink
import okhttp3.Cache
import okhttp3.HttpUrl.Companion.toHttpUrl
import okhttp3.OkHttpClient
import okhttp3.dnsoverhttps.DnsOverHttps
import java.net.InetAddress
import java.util.concurrent.TimeUnit
import org.objectweb.asm.MethodVisitor
import org.schabi.newpipe.extractor.NewPipe
import kotlinx.serialization.json.Json
import kotlinx.serialization.json.JsonArray
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.buildJsonArray
import kotlinx.serialization.json.buildJsonObject
import kotlinx.serialization.json.put
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.withContext
import kotlinx.coroutines.withTimeout
import java.util.concurrent.CountDownLatch
import java.util.concurrent.atomic.AtomicBoolean
import java.io.File
import java.net.URLClassLoader
import java.nio.file.Files
import java.security.MessageDigest
import java.util.Collections
import java.util.concurrent.ConcurrentHashMap
import java.util.zip.ZipFile

data class LoadedPluginInfo(
    val path: String,
    val name: String,
    val pluginClassName: String,
    val version: Int?,
    val providers: List<String>,
    val jarPath: String,
    val classLoader: URLClassLoader,
    val instance: BasePlugin,
)

class Cs3PluginHost(private val dataRoot: File, initialDns: String = "system") {
    private val context = Context(dataRoot)
    private val jarCacheDir = File(dataRoot, "jar-cache").apply { mkdirs() }
    private val httpCacheDir = File(dataRoot, "http-cache").apply { mkdirs() }
    private val jsonParser = Json { ignoreUnknownKeys = true }
    private val loadedPlugins = ConcurrentHashMap<String, LoadedPluginInfo>()
    @Volatile
    private var activeDnsMode: String = "system"

    init {
        CloudStreamApp.context = context
        configureNetwork(initialDns)
        runCatching { NewPipe.init(DesktopDownloader()) }
            .onFailure { System.err.println("[cs3-host] NewPipe.init warning: ${it.message}") }
    }

    /**
     * Mirrors Android APK `RequestsHelper.kt` + `DohProviders.kt` network configuration:
     * redirect following, bounded HTTP cache, and optional DNS-over-HTTPS (using
     * `okhttp-dnsoverhttps` already on the runtime classpath). Never weakens TLS checks.
     */
    @Synchronized
    fun configureNetwork(dnsMode: String): String {
        val norm = dnsMode.trim().lowercase()
        val builder = OkHttpClient.Builder()
            .followRedirects(true)
            .followSslRedirects(true)
            .connectTimeout(15, TimeUnit.SECONDS)
            .readTimeout(30, TimeUnit.SECONDS)
            .cache(Cache(httpCacheDir, 32L * 1024L * 1024L))

        val doh: Pair<String, List<String>>? = when (norm) {
            "cloudflare" -> "https://cloudflare-dns.com/dns-query" to listOf(
                "1.1.1.1", "1.0.0.1", "2606:4700:4700::1111", "2606:4700:4700::1001"
            )
            "google" -> "https://dns.google/dns-query" to listOf("8.8.4.4", "8.8.8.8")
            "adguard" -> "https://dns.adguard.com/dns-query" to listOf("94.140.14.140", "94.140.14.141")
            "quad9" -> "https://dns.quad9.net/dns-query" to listOf("9.9.9.9", "149.112.112.112")
            else -> null
        }

        val effectiveMode = if (doh != null) {
            val (url, ips) = doh
            runCatching {
                val bootstrap = builder.build()
                val dns = DnsOverHttps.Builder()
                    .client(bootstrap)
                    .url(url.toHttpUrl())
                    .bootstrapDnsHosts(ips.map { InetAddress.getByName(it) })
                    .build()
                builder.dns(dns)
                norm
            }.getOrElse {
                System.err.println("[cs3-host] DoH init failed for '$norm': ${it.message}")
                "system"
            }
        } else {
            "system"
        }

        val client = builder.build()
        app.baseClient = client
        insecureApp.baseClient = client
        activeDnsMode = effectiveMode
        System.err.println("[cs3-host] Network configured: dns=$effectiveMode")
        return effectiveMode
    }

    @Synchronized
    fun loadCs3(cs3Path: String): JsonObject {
        val file = File(cs3Path)
        require(file.isFile) { "Plugin file not found: $cs3Path" }

        val canonical = file.canonicalPath
        loadedPlugins[canonical]?.let { existing ->
            return pluginInfoJson(existing, cached = true)
        }

        val manifest = ZipFile(file).use { zip ->
            val manifestEntry = zip.getEntry("manifest.json")
                ?: error("Invalid .cs3: missing manifest.json")
            val text = zip.getInputStream(manifestEntry).bufferedReader(Charsets.UTF_8).use { it.readText() }
            jsonParser.decodeFromString(BasePlugin.Manifest.serializer(), text)
        }

        val pluginClassName = manifest.pluginClassName
            ?.takeIf { it.isNotBlank() }
            ?: error("manifest.json missing pluginClassName")

        val jarFile = translateDexToJar(file)
        val loader = URLClassLoader(arrayOf(jarFile.toURI().toURL()), this::class.java.classLoader)

        val beforeProviders = APIHolder.allProviders.toList()
        val beforeCount = beforeProviders.size
        val instance: BasePlugin = try {
            val clazz = loader.loadClass(pluginClassName)
            val obj = clazz.getDeclaredConstructor().newInstance()
            val plugin = obj as? BasePlugin
                ?: error("$pluginClassName does not extend BasePlugin / Plugin")
            plugin.filename = canonical
            if (plugin is Plugin) {
                plugin.load(context)
            } else {
                plugin.load()
            }
            plugin
        } catch (t: Throwable) {
            // Roll back any partially-registered providers BEFORE closing the URLClassLoader
            // so later /home or /search calls never hit ClassNotFoundException on a closed loader.
            val existingSet = beforeProviders.toSet()
            runCatching {
                APIHolder.allProviders.removeAll { !existingSet.contains(it) }
            }
            runCatching { loader.close() }
            val detail = t.message.orEmpty()
            val rootMsg = generateSequence(t) { it.cause }.last().message.orEmpty()
            val combined = "$detail $rootMsg"
            if (combined.contains("android/app/") || combined.contains("android/webkit/")) {
                throw RuntimeException(
                    "Plugin $pluginClassName requires Android UI/WebView classes not available on headless Desktop (${t::class.simpleName}: $rootMsg)",
                    t,
                )
            }
            throw RuntimeException("Failed loading $pluginClassName: ${t::class.simpleName}: ${t.message}", t)
        }

        val addedProviders = APIHolder.allProviders
            .drop(beforeCount)
            .map { it.name }

        val info = LoadedPluginInfo(
            path = canonical,
            name = manifest.name ?: file.nameWithoutExtension,
            pluginClassName = pluginClassName,
            version = manifest.version,
            providers = addedProviders,
            jarPath = jarFile.absolutePath,
            classLoader = loader,
            instance = instance,
        )
        loadedPlugins[canonical] = info
        return pluginInfoJson(info, cached = false)
    }

    private fun translateDexToJar(cs3File: File): File {
        val bytes = cs3File.readBytes()
        val digest = MessageDigest.getInstance("SHA-256").digest(bytes)
        val hash = digest.joinToString("") { "%02x".format(it) }.take(16)
        // v2 suffix ensures old sanitized jars (missing `-impl` Kotlin value-class names) are rebuilt
        val cachedJar = File(jarCacheDir, "${cs3File.nameWithoutExtension}-$hash-v2.jar")
        if (cachedJar.isFile && cachedJar.length() > 0L) {
            return cachedJar
        }

        val dexBytes = ZipFile(cs3File).use { zip ->
            val dexEntry = zip.getEntry("classes.dex")
                ?: error("Invalid .cs3: missing classes.dex")
            zip.getInputStream(dexEntry).use { it.readBytes() }
        }

        val tmpJar = File(jarCacheDir, "${cachedJar.name}.tmp")
        tmpJar.delete()
        try {
            val reader = MultiDexFileReader.open(dexBytes)
            Dex2jar.from(reader)
                .withExceptionHandler(object : DexExceptionHandler {
                    override fun handleFileException(e: Exception?) {
                        System.err.println("[d2j file warn] ${e?.message}")
                    }

                    override fun handleMethodTranslateException(
                        method: Method?,
                        methodNode: DexMethodNode?,
                        mv: MethodVisitor?,
                        e: Exception?,
                    ) {
                        System.err.println("[d2j method warn] $method: ${e?.message}")
                    }
                })
                .dontSanitizeNames(true)
                .topoLogicalSort()
                .to(tmpJar.toPath())

            Files.move(tmpJar.toPath(), cachedJar.toPath(), java.nio.file.StandardCopyOption.REPLACE_EXISTING)
            return cachedJar
        } finally {
            if (tmpJar.exists()) tmpJar.delete()
        }
    }

    fun listProviders(): JsonArray = buildJsonArray {
        for (api in APIHolder.allProviders) {
            add(buildJsonObject {
                put("name", api.name)
                put("mainUrl", api.mainUrl)
                put("lang", api.lang)
                put("hasMainPage", api.hasMainPage)
                put("sourcePlugin", api.sourcePlugin ?: "")
                put("supportedTypes", buildJsonArray {
                    api.supportedTypes.forEach { add(JsonPrimitive(it.name)) }
                })
                put("mainPages", buildJsonArray {
                    api.mainPage.filter { it.data.isNotBlank() || it.name.isNotBlank() }.forEach { mp ->
                        add(buildJsonObject {
                            put("name", mp.name)
                            put("data", mp.data)
                            put("horizontalImages", mp.horizontalImages)
                        })
                    }
                })
            })
        }
    }

    fun listLoadedPlugins(): JsonArray = buildJsonArray {
        loadedPlugins.values.forEach { add(pluginInfoJson(it, cached = true)) }
    }

    fun findProvider(name: String): MainAPI {
        return APIHolder.allProviders.firstOrNull { it.name.equals(name, ignoreCase = true) }
            ?: error("Provider not found: $name")
    }

    suspend fun getHome(providerName: String, page: Int = 1, sectionData: String? = null): JsonObject {
        val api = findProvider(providerName)
        val mp = if (!sectionData.isNullOrBlank()) {
            api.mainPage.firstOrNull { it.data == sectionData } ?: api.mainPage.firstOrNull()
        } else {
            api.mainPage.firstOrNull()
        }
        val req = MainPageRequest(
            name = mp?.name ?: "Home",
            data = sectionData ?: mp?.data ?: "",
            horizontalImages = mp?.horizontalImages ?: false,
        )
        val res = withTimeout(18_000L) {
            api.getMainPage(page, req)
        }
        return buildJsonObject {
            put("provider", api.name)
            put("hasNext", res?.hasNext ?: false)
            put("sections", buildJsonArray {
                res?.items?.forEach { list ->
                    add(buildJsonObject {
                        put("name", list.name)
                        put("isHorizontal", list.isHorizontalImages)
                        put("items", buildJsonArray {
                            list.list.forEach { add(searchResponseJson(it)) }
                        })
                    })
                }
            })
        }
    }

    suspend fun search(providerName: String, query: String, page: Int = 1): JsonObject {
        val api = findProvider(providerName)
        val safePage = page.coerceAtLeast(1)
        var hasNext = false
        val results = withTimeout(14_000L) {
            val paged = runCatching { api.search(query, safePage) }.getOrNull()
            if (paged != null) {
                hasNext = paged.hasNext
                paged.items
            } else if (safePage == 1) {
                api.search(query) ?: emptyList()
            } else {
                emptyList()
            }
        }
        return buildJsonObject {
            put("provider", api.name)
            put("page", safePage)
            put("hasNext", hasNext)
            put("items", buildJsonArray {
                results.forEach { add(searchResponseJson(it)) }
            })
        }
    }

    suspend fun load(providerName: String, url: String): JsonObject {
        val api = findProvider(providerName)
        val res: LoadResponse = api.load(url) ?: error("Provider returned null for $url")
        return buildJsonObject {
            put("name", res.name)
            put("url", res.url)
            put("apiName", res.apiName)
            put("type", res.type.name)
            put("posterUrl", res.posterUrl)
            put("backgroundPosterUrl", res.backgroundPosterUrl)
            put("year", res.year)
            put("plot", res.plot)
            put("duration", res.duration)
            put("score", res.score?.toString())
            put("contentRating", res.contentRating)
            put("comingSoon", res.comingSoon)
            put("tags", buildJsonArray { res.tags?.forEach { add(JsonPrimitive(it)) } })
            put("actors", buildJsonArray {
                res.actors?.take(16)?.forEach { actorData ->
                    add(buildJsonObject {
                        put("name", actorData.actor.name)
                        put("role", actorData.roleString)
                        put("image", actorData.actor.image)
                    })
                }
            })
            put("recommendations", buildJsonArray {
                res.recommendations?.take(20)?.forEach { add(searchResponseJson(it)) }
            })
            when (res) {
                is MovieLoadResponse -> {
                    put("dataUrl", res.dataUrl)
                    put("episodes", JsonArray(emptyList()))
                }
                is LiveStreamLoadResponse -> {
                    put("dataUrl", res.dataUrl)
                    put("episodes", JsonArray(emptyList()))
                }
                is TvSeriesLoadResponse -> {
                    put("showStatus", res.showStatus?.name)
                    put("seasonNames", buildJsonArray {
                        res.seasonNames?.forEach { sd ->
                            add(buildJsonObject {
                                put("season", sd.season)
                                put("name", sd.name)
                                put("displaySeason", sd.displaySeason)
                            })
                        }
                    })
                    put("episodes", buildJsonArray { res.episodes.forEach { add(episodeJson(it, dubStatus = null)) } })
                }
                is AnimeLoadResponse -> {
                    put("showStatus", res.showStatus?.name)
                    put("seasonNames", buildJsonArray {
                        res.seasonNames?.forEach { sd ->
                            add(buildJsonObject {
                                put("season", sd.season)
                                put("name", sd.name)
                                put("displaySeason", sd.displaySeason)
                            })
                        }
                    })
                    put("episodes", buildJsonArray {
                        res.episodes.forEach { (dub, list) ->
                            val dubLabel = if (dub.name == "None") null else dub.name
                            list.forEach { add(episodeJson(it, dubStatus = dubLabel)) }
                        }
                    })
                }
                else -> {
                    put("episodes", JsonArray(emptyList()))
                }
            }
        }
    }

    suspend fun loadLinks(providerName: String, data: String): JsonObject {
        val api = findProvider(providerName)
        val links = Collections.synchronizedList(mutableListOf<ExtractorLink>())
        val subs = Collections.synchronizedList(mutableListOf<SubtitleFile>())
        val startedMs = System.currentTimeMillis()
        val done = CountDownLatch(1)
        val okFlag = AtomicBoolean(false)
        val timedOut = AtomicBoolean(false)
        val errRef = java.util.concurrent.atomic.AtomicReference<Throwable?>(null)

        // Use a hard wall-clock latch instead of cooperative withTimeoutOrNull because
        // plugins often perform blocking OkHttp/Jsoup calls inside loadLinks that ignore cancellation.
        val worker = Thread {
            try {
                val res = runBlocking(Dispatchers.IO) {
                    api.loadLinks(
                        data = data,
                        isCasting = false,
                        subtitleCallback = { if (!timedOut.get()) subs.add(it) },
                        callback = { if (!timedOut.get()) links.add(it) },
                    )
                }
                okFlag.set(res)
            } catch (t: Throwable) {
                errRef.set(t)
            } finally {
                done.countDown()
            }
        }.apply {
            isDaemon = true
            name = "cs3-links-${api.name}"
            start()
        }

        val finished = withContext(Dispatchers.IO) {
            done.await(28L, TimeUnit.SECONDS)
        }
        if (!finished) {
            timedOut.set(true)
            worker.interrupt()
        }

        val elapsedMs = System.currentTimeMillis() - startedMs
        val linkSnapshot = synchronized(links) { links.toList() }
        val subSnapshot = synchronized(subs) { subs.toList() }
        val err = errRef.get()
        if (err != null && linkSnapshot.isEmpty()) {
            throw err
        }
        val ok = if (finished) okFlag.get() else linkSnapshot.isNotEmpty()
        System.err.println(
            "[cs3-host] loadLinks provider=${api.name} dataLen=${data.length} ok=$ok timedOut=${!finished} links=${linkSnapshot.size} subs=${subSnapshot.size} ms=$elapsedMs",
        )
        return buildJsonObject {
            put("provider", api.name)
            put("ok", true)
            put("returned", ok)
            put("links", buildJsonArray {
                linkSnapshot.forEach { l ->
                    add(buildJsonObject {
                        put("source", l.source)
                        put("name", l.name)
                        put("url", l.url)
                        put("referer", l.referer)
                        put("quality", l.quality)
                        put("isM3u8", l.isM3u8)
                        put("type", l.type.name)
                        put("headers", buildJsonObject {
                            l.getAllHeaders().forEach { (k, v) -> put(k, v) }
                        })
                    })
                }
            })
            put("subtitles", buildJsonArray {
                subSnapshot.forEach { s ->
                    add(buildJsonObject {
                        put("lang", s.lang)
                        put("url", s.url)
                        put("headers", buildJsonObject {
                            s.headers?.forEach { (k, v) -> put(k, v) }
                        })
                    })
                }
            })
        }
    }

    private fun pluginInfoJson(info: LoadedPluginInfo, cached: Boolean): JsonObject = buildJsonObject {
        put("ok", true)
        put("cached", cached)
        put("name", info.name)
        put("path", info.path)
        put("pluginClassName", info.pluginClassName)
        put("version", info.version)
        put("jarPath", info.jarPath)
        put("providers", buildJsonArray { info.providers.forEach { add(JsonPrimitive(it)) } })
    }

    private fun searchResponseJson(item: SearchResponse): JsonObject = buildJsonObject {
        put("name", item.name)
        put("url", item.url)
        put("apiName", item.apiName)
        put("type", item.type?.name ?: "Movie")
        put("posterUrl", item.posterUrl)
        put("quality", item.quality?.name)
        put("score", item.score?.toString())
    }

    private fun episodeJson(ep: Episode, dubStatus: String?): JsonObject = buildJsonObject {
        put("data", ep.data)
        put("name", ep.name)
        put("season", ep.season)
        put("episode", ep.episode)
        put("posterUrl", ep.posterUrl)
        put("description", ep.description)
        put("runTime", ep.runTime)
        put("score", ep.score?.toString())
        put("dateMs", ep.date)
        put("dubStatus", dubStatus)
    }
}
