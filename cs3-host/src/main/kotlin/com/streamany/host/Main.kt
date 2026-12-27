package com.streamany.host

import com.sun.net.httpserver.HttpExchange
import com.sun.net.httpserver.HttpServer
import kotlinx.coroutines.runBlocking
import kotlinx.serialization.json.Json
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.buildJsonObject
import kotlinx.serialization.json.jsonPrimitive
import kotlinx.serialization.json.put
import java.io.File
import java.net.InetSocketAddress
import java.net.URLDecoder
import java.nio.charset.StandardCharsets
import java.util.concurrent.Executors

fun main(args: Array<String>) {
    val portArg = args.firstOrNull { it.startsWith("--port=") }?.removePrefix("--port=")?.toIntOrNull() ?: 0
    val dataArg = args.firstOrNull { it.startsWith("--data-dir=") }?.removePrefix("--data-dir=")
    val dnsArg = args.firstOrNull { it.startsWith("--dns=") }?.removePrefix("--dns=")?.trim().orEmpty().ifEmpty { "system" }
    val dataRoot = if (!dataArg.isNullOrBlank()) {
        File(dataArg)
    } else {
        File(System.getProperty("user.home"), ".local/share/stream-any/cs3-host")
    }
    dataRoot.mkdirs()

    val host = Cs3PluginHost(dataRoot, initialDns = dnsArg)
    val server = HttpServer.create(InetSocketAddress("127.0.0.1", portArg), 0)
    server.executor = Executors.newCachedThreadPool()

    server.createContext("/health") { ex ->
        respondJson(ex, 200, buildJsonObject {
            put("ok", true)
            put("service", "stream-any-cs3-host")
            put("dataDir", dataRoot.absolutePath)
        })
    }

    server.createContext("/config") { ex ->
        handle(ex) {
            val body = ex.requestBody.bufferedReader(StandardCharsets.UTF_8).use { it.readText() }
            val req = Json.decodeFromString(JsonObject.serializer(), body)
            val dns = req["dns"]?.jsonPrimitive?.content ?: "system"
            val applied = host.configureNetwork(dns)
            buildJsonObject {
                put("ok", true)
                put("dns", applied)
            }
        }
    }

    server.createContext("/plugins") { ex ->
        handle(ex) {
            buildJsonObject {
                put("ok", true)
                put("plugins", host.listLoadedPlugins())
            }
        }
    }

    server.createContext("/plugins/load") { ex ->
        handle(ex) {
            val body = ex.requestBody.bufferedReader(StandardCharsets.UTF_8).use { it.readText() }
            val req = Json.decodeFromString(JsonObject.serializer(), body)
            val path = req["path"]?.jsonPrimitive?.content ?: error("Missing 'path'")
            host.loadCs3(path)
        }
    }

    server.createContext("/providers") { ex ->
        handle(ex) {
            buildJsonObject {
                put("ok", true)
                put("providers", host.listProviders())
            }
        }
    }

    server.createContext("/home") { ex ->
        handle(ex) {
            val q = parseQuery(ex.requestURI.rawQuery)
            val provider = q["provider"] ?: error("Missing 'provider'")
            val page = q["page"]?.toIntOrNull() ?: 1
            val section = q["section"]
            runBlocking { host.getHome(provider, page, section) }
        }
    }

    server.createContext("/search") { ex ->
        handle(ex) {
            val q = parseQuery(ex.requestURI.rawQuery)
            val provider = q["provider"] ?: error("Missing 'provider'")
            val query = q["q"] ?: error("Missing 'q'")
            val page = q["page"]?.toIntOrNull() ?: 1
            runBlocking { host.search(provider, query, page) }
        }
    }

    server.createContext("/load") { ex ->
        handle(ex) {
            val (provider, url) = if (ex.requestMethod.equals("POST", ignoreCase = true)) {
                val body = ex.requestBody.bufferedReader(StandardCharsets.UTF_8).use { it.readText() }
                val req = Json.decodeFromString(JsonObject.serializer(), body)
                (req["provider"]?.jsonPrimitive?.content ?: error("Missing 'provider'")) to
                    (req["url"]?.jsonPrimitive?.content ?: error("Missing 'url'"))
            } else {
                val q = parseQuery(ex.requestURI.rawQuery)
                (q["provider"] ?: error("Missing 'provider'")) to
                    (q["url"] ?: error("Missing 'url'"))
            }
            runBlocking { host.load(provider, url) }
        }
    }

    server.createContext("/links") { ex ->
        handle(ex) {
            val (provider, data) = if (ex.requestMethod.equals("POST", ignoreCase = true)) {
                val body = ex.requestBody.bufferedReader(StandardCharsets.UTF_8).use { it.readText() }
                val req = Json.decodeFromString(JsonObject.serializer(), body)
                (req["provider"]?.jsonPrimitive?.content ?: error("Missing 'provider'")) to
                    (req["data"]?.jsonPrimitive?.content ?: error("Missing 'data'"))
            } else {
                val q = parseQuery(ex.requestURI.rawQuery)
                (q["provider"] ?: error("Missing 'provider'")) to
                    (q["data"] ?: error("Missing 'data'"))
            }
            runBlocking { host.loadLinks(provider, data) }
        }
    }

    server.start()
    val boundPort = server.address.port
    // Machine-readable startup line consumed by the Rust desktop launcher
    println("READY port=$boundPort")
    System.out.flush()

    Runtime.getRuntime().addShutdownHook(Thread { server.stop(0) })
    Thread.currentThread().join()
}

private fun handle(ex: HttpExchange, block: () -> JsonObject) {
    try {
        respondJson(ex, 200, block())
    } catch (t: Throwable) {
        val sw = java.io.StringWriter()
        t.printStackTrace(java.io.PrintWriter(sw))
        System.err.println("[cs3-host] ${ex.requestURI}:\n$sw")
        val root = generateSequence(t) { it.cause }.last()
        val topFrame = root.stackTrace.firstOrNull()?.let { " @ ${it.className}.${it.methodName}:${it.lineNumber}" } ?: ""
        val msg = t.message.orEmpty()
        val summary = if (msg.contains("requires Android UI/Sync classes")) {
            msg
        } else {
            "${root::class.java.simpleName}: ${root.message ?: "(no message)"}$topFrame"
        }
        respondJson(ex, 500, buildJsonObject {
            put("ok", false)
            put("error", summary)
        })
    }
}

private fun respondJson(ex: HttpExchange, status: Int, obj: JsonObject) {
    val bytes = obj.toString().toByteArray(StandardCharsets.UTF_8)
    ex.responseHeaders.set("Content-Type", "application/json; charset=utf-8")
    ex.sendResponseHeaders(status, bytes.size.toLong())
    ex.responseBody.use { it.write(bytes) }
}

private fun parseQuery(raw: String?): Map<String, String> {
    if (raw.isNullOrBlank()) return emptyMap()
    val map = mutableMapOf<String, String>()
    for (pair in raw.split('&')) {
        val idx = pair.indexOf('=')
        if (idx > 0) {
            val k = URLDecoder.decode(pair.substring(0, idx), StandardCharsets.UTF_8)
            val v = URLDecoder.decode(pair.substring(idx + 1), StandardCharsets.UTF_8)
            map[k] = v
        }
    }
    return map
}
