import React from 'react'
import ReactDOM from 'react-dom/client'

import { App, createDefaultStore } from './App'
import './styles.css'

const store = createDefaultStore()

ReactDOM.createRoot(document.getElementById('root') as HTMLElement).render(
  <React.StrictMode>
    <App store={store} />
  </React.StrictMode>,
)
