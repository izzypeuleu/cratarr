package app.cratarr

import org.json.JSONObject

/** A text field as the server sent it: empty when it is missing or null. Android's `optString` gives a JSON null as the text
 *  "null", so a field the server may send as null is read through this. */
internal fun JSONObject.text(name: String): String = if (isNull(name)) "" else optString(name)
