package io.github.hkvk.unabridged.ui.settings

import android.content.res.AssetManager

/** One change: its opening bold sentence, when it has one, and the rest. */
data class Change(val title: String?, val body: String)

data class Release(val version: String, val changes: List<Change>)

fun readWhatsNew(assets: AssetManager): Release? =
    newestRelease(assets.open("whats_new.md").bufferedReader().use { it.readText() })

/** The first version in a changelog that has any changes. */
fun newestRelease(changelog: String): Release? = changelog.split("\n## ").drop(1).map { section ->
    val lines = section.lines()
    Release(lines.first().trim(), lines.filter { it.startsWith("- ") }.map { change(it.removePrefix("- ").trim()) })
}.find { it.changes.isNotEmpty() }

private fun change(line: String): Change {
    val title = line.removePrefix("**").substringBefore("**")
    if (!line.startsWith("**") || title.length + 4 > line.length) return Change(null, line)
    return Change(title, line.drop(title.length + 4).trim())
}
