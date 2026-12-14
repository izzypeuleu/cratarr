package app.cratarr

import org.json.JSONObject

/** A JSONObject that reads as Android's own does where the JVM's org.json differs: Android's `optString` gives a JSON null as
 *  the text "null" (the JVM's gives the fallback), so what the app reads on a phone is what the tests read. */
class AndroidJson(json: String) : JSONObject(json) {
    override fun optString(key: String?, defaultValue: String): String = opt(key)?.toString() ?: defaultValue
}
