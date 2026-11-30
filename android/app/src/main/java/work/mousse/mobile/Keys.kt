package work.mousse.mobile

import android.content.Context
import android.os.Build
import android.security.keystore.KeyGenParameterSpec
import android.security.keystore.KeyProperties
import android.security.keystore.StrongBoxUnavailableException
import java.io.File
import java.math.BigInteger
import java.security.GeneralSecurityException
import java.security.KeyPairGenerator
import java.security.ProviderException
import java.security.KeyStore
import java.security.Signature
import java.security.interfaces.ECPublicKey
import java.security.spec.ECGenParameterSpec
import uniffi.mousse_mobile_core.IdentityException
import uniffi.mousse_mobile_core.MobileIdentity
import uniffi.mousse_mobile_core.PlatformIdentitySigner

internal class AndroidIdentitySigner(alias: String = "work.mousse.mobile.identity.v1") :
    PlatformIdentitySigner {
    private val entry = loadOrCreate(alias)

    override fun publicKeySec1(): ByteArray {
        val point = (entry.certificate.publicKey as ECPublicKey).w
        return byteArrayOf(4) + coordinate(point.affineX) + coordinate(point.affineY)
    }

    override fun signDer(record: ByteArray): ByteArray = try {
        Signature.getInstance("SHA256withECDSA").run {
            initSign(entry.privateKey)
            update(record)
            sign()
        }
    } catch (_: GeneralSecurityException) {
        throw IdentityException.PlatformKey()
    } catch (_: ProviderException) {
        throw IdentityException.PlatformKey()
    }

    private fun coordinate(value: BigInteger): ByteArray {
        val encoded = value.toByteArray()
        val start = if (encoded.size > 32 && encoded[0] == 0.toByte()) 1 else 0
        val length = encoded.size - start
        require(length <= 32)
        return ByteArray(32).also { encoded.copyInto(it, 32 - length, start) }
    }

    companion object {
        @Synchronized
        private fun loadOrCreate(alias: String): KeyStore.PrivateKeyEntry {
            val store = KeyStore.getInstance("AndroidKeyStore").apply { load(null) }
            if (!store.containsAlias(alias)) {
                if (Build.VERSION.SDK_INT >= 28) {
                    try {
                        generate(alias, strongBox = true)
                    } catch (_: StrongBoxUnavailableException) {
                        generate(alias, strongBox = false)
                    }
                } else {
                    generate(alias, strongBox = false)
                }
            }
            return store.getEntry(alias, null) as KeyStore.PrivateKeyEntry
        }

        private fun generate(alias: String, strongBox: Boolean) {
            val spec = KeyGenParameterSpec.Builder(alias, KeyProperties.PURPOSE_SIGN)
                .setAlgorithmParameterSpec(ECGenParameterSpec("secp256r1"))
                .setDigests(KeyProperties.DIGEST_SHA256)
            if (Build.VERSION.SDK_INT >= 28 && strongBox) spec.setIsStrongBoxBacked(true)
            KeyPairGenerator.getInstance(KeyProperties.KEY_ALGORITHM_EC, "AndroidKeyStore").run {
                initialize(spec.build())
                generateKeyPair()
            }
        }
    }
}

internal fun openMobileIdentity(context: Context): MobileIdentity {
    val directory = File(context.noBackupFilesDir, "caller")
    check(directory.mkdirs() || directory.isDirectory)
    return MobileIdentity(AndroidIdentitySigner(), directory.absolutePath).also { it.checkSession() }
}
