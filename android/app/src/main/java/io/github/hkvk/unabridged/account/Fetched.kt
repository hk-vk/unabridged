package io.github.hkvk.unabridged.account

import androidx.compose.runtime.Stable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import io.github.hkvk.unabridged.audible.AudibleException
import io.github.hkvk.unabridged.audible.Problem
import kotlinx.coroutines.flow.Flow

/** Something Audible is asked for. What came stays while it is asked again. */
@Stable
class Fetched<T>(value: T? = null, problem: Problem? = null, busy: Boolean = true) {
    var value by mutableStateOf(value)
        private set
    var problem by mutableStateOf(problem)
        private set

    /** Whether more may still come. */
    var busy by mutableStateOf(busy)
        private set

    suspend fun fetch(answers: Flow<T>) {
        problem = null
        busy = true
        try {
            answers.collect { value = it }
        } catch (error: AudibleException) {
            problem = error.problem
        }
        busy = false
    }
}
