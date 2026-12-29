package io.github.hkvk.unabridged.ui

import android.content.ActivityNotFoundException
import android.content.Context
import android.content.Intent
import android.widget.Toast
import androidx.core.content.FileProvider
import java.io.File

/** Hands a copy of [pdf] to whichever app reads PDFs, which may see nothing else of ours. */
fun showPdf(context: Context, pdf: File, title: String) {
    val shared = File(context.cacheDir, "pdfs/${title.replace(Regex("[^\\p{L}\\p{N} ]"), "").trim().ifEmpty { "Companion" }}.pdf")
    pdf.copyTo(shared, overwrite = true)
    val address = FileProvider.getUriForFile(context, "${context.packageName}.pdfs", shared)
    val view = Intent(Intent.ACTION_VIEW).setDataAndType(address, "application/pdf")
        .addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION or Intent.FLAG_ACTIVITY_NEW_TASK)
    try {
        context.startActivity(view)
    } catch (_: ActivityNotFoundException) {
        Toast.makeText(context, "No app on this phone opens PDFs", Toast.LENGTH_LONG).show()
    }
}
