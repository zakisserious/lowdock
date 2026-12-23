import QtQuick
import Quickshell

// The weather at a place that was chosen in the settings, from Open-Meteo. Only where that is gets sent.
Scope {
    id: weather

    required property var place // { name, latitude, longitude }, or null
    required property bool fahrenheit
    required property bool seen

    readonly property int every: 30 * 60 * 1000
    property var now: null // { warmth, code, day }
    property var hours: [] // { at, warmth, code, day, wet }, for some days
    property var days: [] // { date, low, high, code, wet }
    property int offset: 0 // that place's clock, in seconds from UTC
    property real asked: 0
    property real answered: 0
    property bool failed: false
    property bool unreached: false // as before there is a network, so that is tried again sooner
    readonly property string shortPlace: place?.name.split(",")[0] ?? ""
    readonly property string where: place ? `latitude=${Number(place.latitude).toFixed(2)}&longitude=${Number(place.longitude).toFixed(2)}` : ""

    onWhereChanged: {
        now = null;
        hours = [];
        days = [];
        failed = false;
        unreached = false;
        asked = 0;
        if (seen && where)
            wait.restart();
    }

    Timer {
        id: wait

        readonly property int pause: weather.unreached ? 5 * 60 * 1000 : weather.every

        // At once if it is time when a dock comes in sight
        interval: weather.seen ? Math.max(50, Math.min(pause, weather.asked + pause - Date.now())) : pause
        running: weather.seen && weather.where !== ""
        onTriggered: weather.ask()
    }

    onSeenChanged: {
        if (seen && now && Date.now() - answered > 6 * 3600 * 1000)
            now = null; // too old to say
    }

    // Someone looks at it, and there is nothing: worth another try
    function look(): void {
        if (failed && Date.now() - asked > 60000)
            ask();
    }

    function ask(): void {
        const from = where;
        if (!from)
            return;
        asked = Date.now();
        if (seen)
            wait.restart();
        const request = new XMLHttpRequest();
        request.onreadystatechange = () => {
            if (request.readyState !== XMLHttpRequest.DONE || from !== weather.where)
                return;
            unreached = request.status === 0;
            try {
                if (request.status !== 200)
                    throw request.status;
                read(JSON.parse(request.responseText));
                answered = Date.now();
                failed = false;
            } catch (e) {
                failed = true;
            }
        };
        request.open("GET", `https://api.open-meteo.com/v1/forecast?${from}&current=temperature_2m,weather_code,is_day&hourly=temperature_2m,weather_code,is_day,precipitation_probability&daily=weather_code,temperature_2m_max,temperature_2m_min,precipitation_probability_max&timezone=auto&forecast_days=7`);
        request.send();
    }

    function read(said: var): void {
        const h = said.hourly, d = said.daily, c = said.current;
        now = { warmth: c.temperature_2m, code: c.weather_code, day: !!c.is_day };
        hours = h.time.map((at, i) => ({ at, warmth: h.temperature_2m[i], code: h.weather_code[i], day: !!h.is_day[i], wet: h.precipitation_probability[i] ?? 0 }));
        days = d.time.map((date, i) => ({ date, low: d.temperature_2m_min[i], high: d.temperature_2m_max[i], code: d.weather_code[i], wet: d.precipitation_probability_max[i] ?? 0 }));
        offset = said.utc_offset_seconds;
    }

    // The next 24 hours there, from the one it is
    function ahead(): var {
        const hour = new Date(Date.now() + offset * 1000).toISOString().slice(0, 13);
        const first = hours.findIndex(h => h.at.slice(0, 13) >= hour);
        return first < 0 ? [] : hours.slice(first, first + 24);
    }

    function daysAhead(): var {
        const today = new Date(Date.now() + offset * 1000).toISOString().slice(0, 10);
        return days.filter(d => d.date >= today);
    }

    function degrees(celsius: real): string {
        const n = Math.round(fahrenheit ? celsius * 1.8 + 32 : celsius);
        return `${n === 0 ? 0 : n}\u00b0`.replace("-", "\u2212");
    }

    // What to draw on the dock's glass: rain, snow or sunlight, or nothing for a dry cloud or night
    function sky(code: int, day: bool): string {
        if (code >= 71 && code <= 77 || code === 85 || code === 86)
            return "snow";
        if (code >= 95 || code >= 51 && code <= 67 || code >= 80 && code <= 82)
            return "rain";
        return day && code <= 2 ? "sun" : "";
    }

    // The World Meteorological Organization's numbers
    function icon(code: int, day: bool): string {
        if (code <= 1)
            return day ? "weather-clear" : "weather-night";
        if (code === 2)
            return day ? "weather-partly" : "weather-cloud";
        if (code === 3)
            return "weather-cloud";
        if (code <= 48)
            return "weather-fog";
        if (code >= 95)
            return "weather-storm";
        return code >= 71 && code <= 77 || code === 85 || code === 86 ? "weather-snow" : "weather-rain";
    }

    function say(code: int): string {
        return ({
                0: "Clear", 1: "Mostly clear", 2: "Partly cloudy", 3: "Cloudy", 45: "Fog", 48: "Freezing fog",
                51: "Light drizzle", 53: "Drizzle", 55: "Heavy drizzle", 56: "Freezing drizzle", 57: "Freezing drizzle",
                61: "Light rain", 63: "Rain", 65: "Heavy rain", 66: "Freezing rain", 67: "Freezing rain",
                71: "Light snow", 73: "Snow", 75: "Heavy snow", 77: "Snow grains", 80: "Light showers", 81: "Showers",
                82: "Heavy showers", 85: "Snow showers", 86: "Heavy snow showers", 95: "Thunderstorm",
                96: "Thunderstorm with hail", 99: "Thunderstorm with hail"
            })[code] ?? "Unknown";
    }
}
