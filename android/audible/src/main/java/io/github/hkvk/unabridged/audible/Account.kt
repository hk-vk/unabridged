package io.github.hkvk.unabridged.audible

import io.github.hkvk.unabridged.audible.bridge.Store as BridgeStore

/** A country's Audible store. An account belongs to one. */
data class Store(val code: String, val name: String)

internal fun BridgeStore.toStore() = Store(code, name)

/** The first of [countries] that has a store. They are ISO codes, best guess first. */
internal fun storeFor(countries: List<String?>, stores: List<Store>): Store =
    countries.firstNotNullOfOrNull { country ->
        val code = country?.lowercase().let { if (it == "gb") "uk" else it }
        stores.find { it.code == code }
    } ?: stores.first()

sealed interface Account {
    /** Still finding out, or signing out. */
    data object Loading : Account

    data object SignedOut : Account

    data class SignedIn(val name: String?, val store: Store) : Account
}

sealed interface SignIn {
    data object Idle : SignIn

    /** The person is in their browser. [problem] says why the last address didn't do. */
    data class Waiting(val store: Store, val problem: Problem? = null) : SignIn

    data class Connecting(val store: Store) : SignIn
}
