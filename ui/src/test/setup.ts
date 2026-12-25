import '@testing-library/jest-dom/vitest'
import { configure } from '@testing-library/dom'

// Une machine chargée met parfois plus d'une seconde à charger un module.
configure({ asyncUtilTimeout: 4000 })
