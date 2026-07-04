import { render, screen } from '@testing-library/react';
import App from './App.jsx';
import { I18nProvider } from './lib/i18n.jsx';
import { ThemeProvider } from './lib/theme.jsx';
import { AppSettingsProvider } from './state/AppSettingsContext.jsx';
import { TaskLogProvider } from './state/TaskLogContext.jsx';

test('renders app shell', () => {
  render(
    <I18nProvider>
      <ThemeProvider>
        <AppSettingsProvider>
          <TaskLogProvider>
            <App />
          </TaskLogProvider>
        </AppSettingsProvider>
      </ThemeProvider>
    </I18nProvider>
  );
  expect(screen.getByText(/BlockchainKit/i)).toBeInTheDocument();
});
