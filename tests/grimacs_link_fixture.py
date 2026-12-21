"""Scenario generator: `Docs`, a link to the folder `Documents`, in the storage root (the sim computer's home)."""
import os
import sys

os.symlink('Documents', os.path.join(sys.argv[1], 'Docs'))
