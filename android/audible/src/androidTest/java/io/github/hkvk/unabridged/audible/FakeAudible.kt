package io.github.hkvk.unabridged.audible

import androidx.test.platform.app.InstrumentationRegistry
import io.github.hkvk.unabridged.audible.bridge.useMockServer
import java.util.concurrent.CopyOnWriteArrayList
import java.util.concurrent.TimeUnit
import mockwebserver3.Dispatcher
import mockwebserver3.MockResponse
import mockwebserver3.MockWebServer
import mockwebserver3.RecordedRequest
import okio.Buffer
import org.json.JSONObject

const val HOBBIT = "B002V5D7RU"

/** The recorded licence only opens for a device with this serial. */
const val SERIAL = "Ab3dEf6hIj9kLm2nOp5qRs8tUv1wXy4zAb7cDe0f"
const val REDIRECT = "https://www.amazon.com/ap/maplanding?openid.oa2.authorization_code=ANcode"

/** Audible's servers as far as the tests need them, running on the device. */
class FakeAudible : Dispatcher(), AutoCloseable {
    private val server = MockWebServer()
    val asked = CopyOnWriteArrayList<String>()

    /** Answers that replace the usual ones, by path. */
    val answers = HashMap<String, MockResponse>()

    init {
        server.dispatcher = this
        server.start()
        useMockServer(server.url("/").toString())
    }

    override fun dispatch(request: RecordedRequest): MockResponse {
        val path = request.url.encodedPath
        asked += "${request.method} $path"
        return answers[path] ?: when (path) {
            "/auth/register" -> ok(registered(request.body!!.utf8()))
            "/auth/deregister" -> ok("{}")
            "/1.0/library" -> ok(fixture("library_page1.json"))
            "/1.0/content/$HOBBIT/licenserequest" -> ok(license())
            "/$HOBBIT.aaxc" -> audio(request.headers["Range"])
            "/1.0/stats/status/finished" -> ok("""{"mark_as_finished_status_list":[]}""")
            else -> MockResponse(code = 404)
        }
    }

    /** Slow enough to be stopped halfway. */
    private fun audio(range: String?): MockResponse {
        val file = encrypted()
        val (from, to) = range.orEmpty().removePrefix("bytes=").split("-").let { it.first().toIntOrNull() to it.last().toIntOrNull() }
        val start = from ?: 0
        val end = minOf(to ?: file.lastIndex, file.lastIndex)
        val answer = MockResponse.Builder()
            .body(Buffer().write(file, start, end + 1 - start))
            .throttleBody(2048, 200, TimeUnit.MILLISECONDS)
        if (range != null) answer.code(206).setHeader("Content-Range", "bytes $start-$end/${file.size}")
        return answer.build()
    }

    override fun close() {
        server.close()
    }

    private fun registered(body: String): String {
        val serial = JSONObject(body).getJSONObject("registration_data").getString("device_serial")
        return fixture("register_response.json")
            .replace("PRIVATE_KEY_PLACEHOLDER", fixture("test_rsa_key.pem").replace("\n", "\\n"))
            .replace(SERIAL, serial)
    }

    private fun license() = fixture("license_aaxc.json")
        .replace("https://dcdn.audible.example/", server.url("/").toString())
        .replace("638582123", encrypted().size.toString())
}

fun ok(body: String) = MockResponse(body = body)

fun encrypted(): ByteArray =
    InstrumentationRegistry.getInstrumentation().context.assets.open("sine.aaxc").use { it.readBytes() }

fun fixture(name: String): String =
    InstrumentationRegistry.getInstrumentation().context.assets.open(name).reader().use { it.readText() }
