package dev.cybertempo.xendale

import android.content.Context
import android.content.pm.PackageInfo
import android.content.pm.PackageManager
import android.os.Build
import android.util.Log
import java.io.File
import java.security.MessageDigest

/**
 * Whether a downloaded file really is an update of this app: the same app, a newer build,
 * from the same maker. Android checks this too before it installs anything; asking first
 * means that a wrong file never gets as far as the installer, and the app can say why.
 */
object UpdateCheck {
    /** What matters about an app package. */
    data class Identity(
        val packageName: String,
        val versionCode: Long,
        /** SHA-256 of the certificates it is signed with now. Empty if unknown. */
        val signers: Set<String>,
        /** Those, and the ones its maker used before and has replaced since. */
        val lineage: Set<String>,
    )

    /** Null if [file] may be handed to the installer, otherwise why not (see updater.dart). */
    fun refusal(context: Context, file: File): String? {
        val pm = context.packageManager
        val update = read(certificateFlags()) { pm.getPackageArchiveInfo(file.path, it) }
        val installed = read(certificateFlags()) { pm.getPackageInfo(context.packageName, it) }
        return refusal(installed ?: return "refused_unreadable", update)
    }

    fun refusal(installed: Identity, update: Identity?): String? = when {
        update == null -> "refused_unreadable"
        update.packageName != installed.packageName -> "refused_package"
        update.versionCode <= installed.versionCode -> "refused_older"
        // Some Android versions don't give the certificates of a file that isn't
        // installed. Its own check, which can't be skipped, then has to do.
        update.signers.isEmpty() || installed.signers.isEmpty() -> null
        !update.lineage.containsAll(installed.signers) -> "refused_signer"
        else -> null
    }

    /** The newer way to ask for certificates first, then the one every version has. */
    @Suppress("DEPRECATION")
    private fun certificateFlags() =
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.P) {
            listOf(PackageManager.GET_SIGNING_CERTIFICATES, PackageManager.GET_SIGNATURES)
        } else {
            listOf(PackageManager.GET_SIGNATURES)
        }

    private fun read(flags: List<Int>, ask: (Int) -> PackageInfo?): Identity? {
        val answers = flags.asSequence().mapNotNull { f ->
            try {
                ask(f)?.let(::identity)
            } catch (e: Exception) {
                Log.w("UpdateCheck", "couldn't read the package", e)
                null
            }
        }
        var last: Identity? = null
        for (a in answers) {
            if (a.signers.isNotEmpty()) return a
            last = a
        }
        return last
    }

    @Suppress("DEPRECATION")
    private fun identity(p: PackageInfo): Identity {
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.P) {
            p.signingInfo?.let { s ->
                val now = digests(s.apkContentsSigners)
                // An app with several signers has no history: all of them must stay.
                val before = if (s.hasMultipleSigners()) now else digests(s.signingCertificateHistory)
                return Identity(p.packageName, p.longVersionCode, now, now + before)
            }
        }
        val code =
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.P) p.longVersionCode
            else p.versionCode.toLong()
        val now = digests(p.signatures)
        return Identity(p.packageName, code, now, now)
    }

    private fun digests(all: Array<android.content.pm.Signature>?): Set<String> =
        all.orEmpty().map { s ->
            MessageDigest.getInstance("SHA-256").digest(s.toByteArray())
                .joinToString("") { "%02x".format(it) }
        }.toSet()
}
