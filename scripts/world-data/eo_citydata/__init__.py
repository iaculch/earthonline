"""Builders of a city's data pack (public/data/<id>/<id>-<kind>).

Python 3 standard library only. One small tracked config per city
(scripts/world-data/cities/<id>.json) names the extent and the projection; a
sources lock beside it pins every raw input by size and SHA-256. Raw inputs
are downloads: they live under the git-ignored external/world-data/<id>/raw/
and are only ever read as data.
"""
