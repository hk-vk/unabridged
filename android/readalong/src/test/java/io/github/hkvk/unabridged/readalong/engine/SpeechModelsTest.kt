package io.github.hkvk.unabridged.readalong.engine

import com.sun.net.httpserver.HttpServer
import java.io.ByteArrayOutputStream
import java.net.InetSocketAddress
import java.security.MessageDigest
import java.util.zip.GZIPOutputStream
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.runBlocking
import org.junit.After
import org.junit.Assert.assertArrayEquals
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder

class SpeechModelsTest {
    @get:Rule
    val folder = TemporaryFolder()

    private val bytes = ByteArray(700_000) { (it * 31).toByte() }
    private val asked = mutableListOf<String?>()
    private var served = bytes
    private val server = HttpServer.create(InetSocketAddress("127.0.0.1", 0), 0).apply {
        createContext("/model") { exchange ->
            val range = exchange.requestHeaders.getFirst("Range").also(asked::add)
            val from = range?.removePrefix("bytes=")?.removeSuffix("-")?.toInt() ?: 0
            exchange.sendResponseHeaders(if (range == null) 200 else 206, (served.size - from).toLong())
            exchange.responseBody.use { it.write(served, from, served.size - from) }
        }
        start()
    }
    private val model = SpeechModel(
        id = "test",
        url = "http://127.0.0.1:${server.address.port}/model",
        bytes = bytes.size.toLong(),
        sha256 = sha256(bytes),
    )

    private fun sha256(of: ByteArray) = MessageDigest.getInstance("SHA-256").digest(of).joinToString("") { "%02x".format(it) }

    @After
    fun stop() = server.stop(0)

    private fun models() = SpeechModels(folder.root, CoroutineScope(Dispatchers.Default), listOf(model))

    private fun SpeechModels.downloadIt(model: SpeechModel = this@SpeechModelsTest.model) = runBlocking {
        download(model)
        state(model).first { it !is ModelState.Downloading }
    }

    @Test
    fun `goes on with what an earlier download left`() {
        folder.root.resolve("test.part").writeBytes(bytes.copyOf(200_000))
        val models = models()
        assertEquals(ModelState.Missing(200_000f / 700_000), models.state(model).value)

        assertEquals(ModelState.Ready, models.downloadIt())
        assertEquals(listOf<String?>("bytes=200000-"), asked)
        assertArrayEquals(bytes, models.file(model).readBytes())
        assertEquals(ModelState.Ready, models().state(model).value)
    }

    @Test
    fun `never installs a damaged file`() {
        served = bytes.copyOf().also { it[5]++ }
        val models = models()
        assertEquals(ModelState.Missing(0f, ModelProblem.Damaged), models.downloadIt())
        assertFalse(models.file(model).exists())

        served = bytes
        assertEquals(ModelState.Ready, models.downloadIt())
    }

    @Test
    fun `unpacks a language pack`() {
        served = ByteArrayOutputStream().also { out -> GZIPOutputStream(out).use { it.write(bytes) } }.toByteArray()
        fun pack(unpacked: Long) = SpeechModel("pack", model.url, served.size.toLong(), sha256(served), unpacked)

        val pack = pack(bytes.size.toLong())
        val models = SpeechModels(folder.root, CoroutineScope(Dispatchers.Default), listOf(pack))
        assertEquals(ModelState.Ready, models.downloadIt(pack))
        assertArrayEquals(bytes, models.file(pack).readBytes())
        assertEquals("nothing else is left", listOf("pack.tzf"), folder.root.list()!!.toList())

        runBlocking { models.delete(pack) }
        val wrong = pack(5)
        assertEquals(
            ModelState.Missing(0f, ModelProblem.Damaged),
            SpeechModels(folder.root, CoroutineScope(Dispatchers.Default), listOf(wrong)).downloadIt(wrong),
        )
        assertEquals(0, folder.root.list()!!.size)
    }

    @Test
    fun `can be deleted`() {
        val models = models()
        models.downloadIt()
        runBlocking { models.delete(model) }
        assertEquals(ModelState.Missing(), models.state(model).value)
        assertFalse(models.file(model).exists())
    }
}
